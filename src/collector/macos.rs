use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::{Datelike, Local, NaiveDate};

use crate::models::{JobSource, ScheduledJob};

pub(super) fn collect_jobs() -> Vec<ScheduledJob> {
    let mut paths = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        paths.push(PathBuf::from(home).join("Library/LaunchAgents"));
    }
    paths.push(PathBuf::from("/Library/LaunchAgents"));

    let launchctl = Command::new("launchctl")
        .arg("list")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    paths
        .iter()
        .flat_map(|path| collect_directory(path, &launchctl))
        .collect()
}

fn collect_directory(directory: &Path, launchctl: &str) -> Vec<ScheduledJob> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "plist")
        })
        .filter_map(|path| parse_plist(path, launchctl))
        .collect()
}

fn parse_plist(path: PathBuf, launchctl: &str) -> Option<ScheduledJob> {
    let output = Command::new("plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(&path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    parse_plist_value(&value, &path, launchctl, Local::now().date_naive())
}

fn parse_plist_value(
    value: &serde_json::Value,
    path: &Path,
    launchctl: &str,
    today: NaiveDate,
) -> Option<ScheduledJob> {
    let label = value.get("Label")?.as_str()?.to_string();
    let args = value
        .get("ProgramArguments")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .collect::<Vec<_>>()
                .join(" ")
        });
    let command = args
        .filter(|text| !text.is_empty())
        .or_else(|| {
            value
                .get("Program")
                .and_then(serde_json::Value::as_str)
                .map(ToString::to_string)
        })
        .unwrap_or_default();
    let mut active_hours = [false; 24];
    let mut schedules = Vec::new();
    if let Some(interval) = value.get("StartCalendarInterval") {
        let entries = interval
            .as_array()
            .map_or_else(|| vec![interval], |items| items.iter().collect());
        for entry in entries {
            for (active, scheduled) in active_hours.iter_mut().zip(calendar_hours(entry, today)) {
                *active |= scheduled;
            }
            schedules.push(format!("calendar {entry}"));
        }
    }
    if let Some(seconds) = value
        .get("StartInterval")
        .and_then(serde_json::Value::as_u64)
        .filter(|seconds| *seconds > 0)
    {
        // shortcut: StartInterval has no wall-clock anchor in a plist; show unknown hours until runtime evidence is available.
        schedules.push(format!("every {seconds}s (hours unknown)"));
    }
    let status = launchctl
        .lines()
        .find_map(|line| {
            let fields = line.split_whitespace().collect::<Vec<_>>();
            match fields.as_slice() {
                [pid, status, name] if *name == label => Some(if pid.parse::<u32>().is_ok() {
                    "running".to_string()
                } else {
                    format!("loaded (exit {status})")
                }),
                _ => None,
            }
        })
        .unwrap_or_else(|| "not loaded / unknown".to_string());
    Some(ScheduledJob {
        id: label.clone(),
        name: label,
        source: JobSource::Launchd,
        schedule_expr: if schedules.is_empty() {
            "on demand".to_string()
        } else {
            schedules.join(", ")
        },
        next_run: "launchd-managed".to_string(),
        last_status: status,
        command,
        active_hours,
        details: format!(
            "Plist: {}\n\n{}",
            path.display(),
            serde_json::to_string_pretty(&value)
                .unwrap_or_else(|_| "Could not format plist details".to_string())
        ),
    })
}

fn calendar_hours(entry: &serde_json::Value, today: NaiveDate) -> [bool; 24] {
    let mut hours = [false; 24];
    if !entry.is_object() {
        return hours;
    }
    let weekday = u64::from(today.weekday().num_days_from_sunday());
    for (field, expected) in [
        ("Month", u64::from(today.month())),
        ("Day", u64::from(today.day())),
        ("Weekday", weekday),
    ] {
        if let Some(value) = entry.get(field) {
            let actual = value.as_u64().map(|value| {
                if field == "Weekday" && value == 7 {
                    0
                } else {
                    value
                }
            });
            if actual != Some(expected) {
                return hours;
            }
        }
    }
    if entry
        .get("Minute")
        .is_some_and(|minute| minute.as_u64().is_none_or(|minute| minute >= 60))
    {
        return hours;
    }
    match entry.get("Hour") {
        None => hours.fill(true),
        Some(value) => {
            if let Some(hour) = value.as_u64().filter(|hour| *hour < 24) {
                hours[hour as usize] = true;
            }
        }
    }
    hours
}

pub(super) fn fetch_job_details(job: &ScheduledJob) -> String {
    job.details.clone()
}

pub(super) fn execute_job(job: &ScheduledJob) -> Result<(), String> {
    let uid = Command::new("id")
        .arg("-u")
        .output()
        .map_err(|error| error.to_string())?;
    if !uid.status.success() {
        return Err("Could not determine current user ID.".to_string());
    }
    let uid = String::from_utf8_lossy(&uid.stdout).trim().to_string();
    super::run_request(
        Command::new("launchctl")
            .arg("kickstart")
            .arg(format!("gui/{uid}/{}", job.id)),
    )
}

#[cfg(test)]
mod tests {
    use super::{calendar_hours, collect_directory, parse_plist_value};
    use chrono::NaiveDate;
    use serde_json::json;
    use std::path::Path;

    #[test]
    fn missing_launch_agents_directory_is_safe() {
        assert!(collect_directory(Path::new("/path/that/does/not/exist"), "").is_empty());
    }

    #[test]
    fn calendar_respects_dates_and_all_hours_when_hour_is_missing() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 5).expect("test date");
        assert_eq!(
            calendar_hours(&json!({"Weekday": 1, "Hour": 2}), today),
            [false; 24]
        );
        assert_eq!(calendar_hours(&json!({"Minute": 15}), today), [true; 24]);
        assert!(calendar_hours(&json!({"Month": 12, "Day": 5, "Hour": 2}), today)[2]);
        assert_eq!(calendar_hours(&json!({"Hour": 24}), today), [false; 24]);
        assert_eq!(calendar_hours(&json!(null), today), [false; 24]);
    }

    #[test]
    fn interval_hours_are_unknown_and_status_uses_exact_label() {
        let value = json!({"Label": "com.example.job", "StartInterval": 7200});
        let today = NaiveDate::from_ymd_opt(2026, 12, 5).expect("test date");
        let job = parse_plist_value(
            &value,
            Path::new("job.plist"),
            "123 0 com.example.job.extra\n- 0 com.example.job",
            today,
        )
        .expect("job");
        assert_eq!(job.active_hours, [false; 24]);
        assert_eq!(job.last_status, "loaded (exit 0)");
        assert!(job.schedule_expr.contains("hours unknown"));
    }
}
