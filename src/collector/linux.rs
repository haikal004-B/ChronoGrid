use std::process::{Command, Stdio};

use chrono::{DateTime, Duration, Local, NaiveTime, TimeZone, Timelike};
use cron::Schedule;

use crate::collector::hours_array;
use crate::models::{JobSource, ScheduledJob};

pub(super) fn collect_jobs() -> Vec<ScheduledJob> {
    let mut jobs = Vec::new();
    if let Ok(output) = Command::new("crontab").arg("-l").output()
        && output.status.success()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        jobs.extend(parse_crontab(&text));
    }

    jobs.extend(read_systemd_timers(false));
    jobs.extend(read_systemd_timers(true));
    jobs
}

fn parse_crontab(text: &str) -> Vec<ScheduledJob> {
    text.lines()
        .enumerate()
        .filter_map(|(line_no, line)| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with('@') {
                return None;
            }
            let mut remaining = line;
            let mut expression = Vec::with_capacity(5);
            for _ in 0..5 {
                let (field, rest) = remaining.split_once(char::is_whitespace)?;
                expression.push(field);
                remaining = rest.trim_start();
            }
            let command = remaining.to_string();
            if command.is_empty() {
                return None;
            }
            let schedules = cron_schedules(&expression)?;
            let (active_hours, next_run) = schedule_for_today(&schedules, Local::now());
            Some(ScheduledJob {
                id: format!("cron:{}", line_no + 1),
                name: command
                    .split_whitespace()
                    .next()
                    .unwrap_or("cron job")
                    .to_string(),
                source: JobSource::Cron,
                schedule_expr: expression.join(" "),
                next_run,
                last_status: "unknown".to_string(),
                command,
                active_hours,
                details: format!("Crontab line {}", line_no + 1),
            })
        })
        .collect()
}

fn cron_schedules(fields: &[&str]) -> Option<Vec<Schedule>> {
    let weekdays = cron_weekdays(fields[4])?;
    let expression = format!(
        "0 {} {} {} {} {weekdays}",
        fields[0], fields[1], fields[2], fields[3]
    );
    let expressions = if !fields[2].starts_with('*') && !fields[4].starts_with('*') {
        // Unix cron joins restricted day-of-month and day-of-week fields with OR, not AND.
        vec![
            format!(
                "0 {} {} {} {} *",
                fields[0], fields[1], fields[2], fields[3]
            ),
            format!("0 {} {} * {} {weekdays}", fields[0], fields[1], fields[3]),
        ]
    } else {
        vec![expression]
    };
    expressions
        .iter()
        .map(|expression| expression.parse().ok())
        .collect()
}

fn cron_weekdays(field: &str) -> Option<String> {
    let weekday = |value: &str| {
        ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"]
            .iter()
            .position(|name| value.eq_ignore_ascii_case(name))
            .or_else(|| value.parse::<usize>().ok().filter(|day| *day <= 7))
    };
    let mut days = [false; 7];
    for item in field.split(',') {
        let (range, step) = match item.split_once('/') {
            Some((range, step)) => (range, step.parse::<usize>().ok().filter(|step| *step > 0)?),
            None => (item, 1),
        };
        let (start, end) = if range == "*" {
            (0, 6)
        } else if let Some((start, end)) = range.split_once('-') {
            (weekday(start)?, weekday(end)?)
        } else {
            let day = weekday(range)?;
            (day, day)
        };
        if start > end {
            return None;
        }
        for day in (start..=end).step_by(step) {
            days[day % 7] = true;
        }
    }
    Some(
        days.iter()
            .enumerate()
            .filter(|(_, included)| **included)
            .map(|(day, _)| (day + 1).to_string())
            .collect::<Vec<_>>()
            .join(","),
    )
}

fn schedule_for_today(schedules: &[Schedule], now: DateTime<Local>) -> ([bool; 24], String) {
    let mut hours = [false; 24];
    let today = now.date_naive();
    let Some(start) = today
        .and_time(NaiveTime::MIN)
        .and_local_timezone(Local)
        .earliest()
    else {
        return (hours, "unknown".to_string());
    };
    let Some(end_naive) = today.succ_opt().map(|date| date.and_time(NaiveTime::MIN)) else {
        return (hours, "unknown".to_string());
    };
    let Some(end) = Local.from_local_datetime(&end_naive).earliest() else {
        return (hours, "unknown".to_string());
    };

    let next_run = schedules
        .iter()
        .filter_map(|schedule| schedule.after(&now).next())
        .min()
        .map(|occurrence| occurrence.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "unknown".to_string());
    let Some(search_start) = start.checked_sub_signed(Duration::nanoseconds(1)) else {
        return (hours, "unknown".to_string());
    };
    for schedule in schedules {
        for occurrence in schedule.after(&search_start) {
            if occurrence >= end {
                break;
            }
            hours[occurrence.hour() as usize] = true;
        }
    }
    (hours, next_run)
}

fn read_systemd_timers(user: bool) -> Vec<ScheduledJob> {
    let mut command = Command::new("systemctl");
    if user {
        command.arg("--user");
    }
    let output = command
        .args(["list-timers", "--all", "--output=json"])
        .output();
    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let value: serde_json::Value = match serde_json::from_slice(&output.stdout) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let Some(rows) = value.as_array() else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| {
            let unit = json_text(row, &["UNIT", "Unit", "unit"])?;
            let next_value = ["NEXT", "Next", "next"]
                .iter()
                .find_map(|key| row.get(*key));
            let next_time = next_value.and_then(systemd_timestamp);
            let next = next_time
                .map(|timestamp| timestamp.format("%m-%d %H:%M").to_string())
                .or_else(|| next_value.and_then(value_text))
                .unwrap_or_else(|| "unknown".to_string());
            let activates =
                json_text(row, &["ACTIVATES", "Activates", "activates"]).unwrap_or_default();
            let (schedule_expr, mut active_hours) = read_timer_schedule(user, &unit);
            if active_hours.iter().all(|active| !active)
                && next_time
                    .is_some_and(|timestamp| timestamp.date_naive() == Local::now().date_naive())
                && let Some(timestamp) = next_time
            {
                active_hours = hours_array(&[timestamp.hour() as u8]);
            }
            let target = if activates.is_empty() {
                unit.clone()
            } else {
                activates.clone()
            };
            Some(ScheduledJob {
                id: target.clone(),
                name: target.clone(),
                source: JobSource::Systemd,
                schedule_expr,
                next_run: next,
                last_status: if user { "user" } else { "system" }.to_string(),
                command: format!(
                    "systemctl {}start {target}",
                    if user { "--user " } else { "" }
                ),
                active_hours,
                details: format!("Timer unit: {unit}\nActivates: {activates}\nTimeline: daily calendar hours, or confirmed next run today only."),
            })
        })
        .collect()
}

fn read_timer_schedule(user: bool, unit: &str) -> (String, [bool; 24]) {
    let mut command = Command::new("systemctl");
    if user {
        command.arg("--user");
    }
    let output = command
        .args([
            "show",
            unit,
            "--no-pager",
            "--property=TimersCalendar",
            "--property=TimersMonotonic",
        ])
        .output();
    let Ok(output) = output else {
        return ("systemd timer".to_string(), [false; 24]);
    };
    if !output.status.success() {
        return ("systemd timer".to_string(), [false; 24]);
    }

    parse_timer_properties(&String::from_utf8_lossy(&output.stdout))
}

fn parse_timer_properties(text: &str) -> (String, [bool; 24]) {
    let mut schedules = Vec::new();
    let mut hours = [false; 24];
    let mut monotonic = false;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("TimersCalendar=") {
            for item in value.split(';') {
                let Some(expression) = item
                    .trim()
                    .trim_start_matches('{')
                    .trim()
                    .strip_prefix("OnCalendar=")
                else {
                    continue;
                };
                let expression = expression.trim().trim_end_matches('}').trim();
                if expression.is_empty() {
                    continue;
                }
                // shortcut: only daily fixed local times are expanded; use next-run evidence for other calendar syntax.
                let fields = expression.split_whitespace().collect::<Vec<_>>();
                if let ["*-*-*", time] = fields.as_slice()
                    && let Ok(time) = NaiveTime::parse_from_str(time, "%H:%M:%S")
                {
                    hours[time.hour() as usize] = true;
                }
                schedules.push(expression.to_string());
            }
        } else if line.starts_with("TimersMonotonic=") && line.contains("On") {
            monotonic = true;
        }
    }
    let label = if !schedules.is_empty() {
        schedules.join("; ")
    } else if monotonic {
        "monotonic timer".to_string()
    } else {
        "systemd timer".to_string()
    };
    (label, hours)
}

fn json_text(row: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| row.get(*key))
        .and_then(value_text)
}

fn value_text(value: &serde_json::Value) -> Option<String> {
    value
        .as_str()
        .map(ToString::to_string)
        .or_else(|| value.as_i64().map(|number| number.to_string()))
}

fn systemd_timestamp(value: &serde_json::Value) -> Option<DateTime<Local>> {
    let micros = value.as_i64()?;
    if micros <= 0 {
        return None;
    }
    DateTime::from_timestamp_micros(micros).map(|timestamp| timestamp.with_timezone(&Local))
}

pub(super) fn fetch_job_details(job: &ScheduledJob) -> String {
    match job.source {
        JobSource::Cron => format!("{}\n\nCrontab entry: {}", job.details, job.command),
        JobSource::Systemd => {
            let mut command = Command::new("journalctl");
            if job.last_status == "user" {
                command.arg("--user");
            }
            let output = command
                .args(["-u", &job.id, "-n", "20", "--no-pager"])
                .output();
            match output {
                Ok(output) => format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                ),
                Err(error) => format!("Could not read journal: {error}"),
            }
        }
        _ => job.details.clone(),
    }
}

pub(super) fn execute_job(job: &ScheduledJob) -> Result<(), String> {
    match job.source {
        JobSource::Cron => {
            let mut child = Command::new("sh")
                .args(["-c", &job.command])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|error| error.to_string())?;
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(())
        }
        JobSource::Systemd => {
            let user = job.last_status == "user";
            let mut command = Command::new("systemctl");
            if user {
                command.arg("--user");
            }
            super::run_request(command.args([
                "--no-ask-password",
                "--no-block",
                "start",
                "--",
                &job.id,
            ]))
        }
        _ => Err("Unsupported job source on Linux.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        cron_schedules, cron_weekdays, parse_crontab, parse_timer_properties, schedule_for_today,
    };
    use chrono::{Local, TimeZone};

    #[test]
    fn parses_five_field_cron_and_ignores_bad_lines() {
        let jobs = parse_crontab("# comment\n0 2 * * * /usr/bin/backup\nnot a schedule\n");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].schedule_expr, "0 2 * * *");
        assert!(jobs[0].active_hours[2]);
    }

    #[test]
    fn includes_midnight_occurrence_in_todays_cron() {
        let jobs = parse_crontab("0 0 * * * /usr/bin/midnight-job\n");
        assert_eq!(jobs.len(), 1);
        assert!(jobs[0].active_hours[0]);
    }

    #[test]
    fn reads_daily_systemd_calendar_hours() {
        let (schedule, hours) = parse_timer_properties(
            "TimersCalendar={ OnCalendar=*-*-* 02:15:00 ; next_elapse=Sun 2026-12-06 02:15:00 WIB }\nTimersMonotonic=",
        );
        assert_eq!(schedule, "*-*-* 02:15:00");
        assert!(hours[2]);
        assert!(!hours[3]);
    }

    #[test]
    fn preserves_shell_whitespace_inside_cron_commands() {
        let jobs = parse_crontab("0\t2  * * * printf 'two  spaces'\n");
        assert_eq!(jobs[0].command, "printf 'two  spaces'");
    }

    #[test]
    fn converts_unix_weekdays_including_sunday_aliases() {
        assert_eq!(cron_weekdays("0,7"), Some("1".to_string()));
        assert_eq!(cron_weekdays("1-5"), Some("2,3,4,5,6".to_string()));
        assert_eq!(cron_weekdays("MON-FRI/2"), Some("2,4,6".to_string()));
        assert_eq!(cron_weekdays("*/0"), None);
    }

    #[test]
    fn joins_restricted_cron_days_with_or_and_keeps_future_next_run() {
        let schedules = cron_schedules(&["0", "2", "1", "*", "1"]).expect("valid cron");
        for day in [1, 7] {
            let now = Local
                .with_ymd_and_hms(2026, 12, day, 3, 0, 0)
                .single()
                .expect("test date");
            let (hours, next) = schedule_for_today(&schedules, now);
            assert!(hours[2]);
            assert_ne!(next, "none today");
            assert_ne!(next, "unknown");
        }
        let now = Local
            .with_ymd_and_hms(2026, 12, 8, 3, 0, 0)
            .single()
            .expect("test date");
        assert_eq!(schedule_for_today(&schedules, now).0, [false; 24]);
    }

    #[test]
    fn does_not_guess_calendar_dates_from_time_alone() {
        for expression in [
            "Mon *-*-* 02:15:00",
            "2027-01-01 02:15:00",
            "*-*-* 02:99:00",
        ] {
            let (_, hours) = parse_timer_properties(&format!(
                "TimersCalendar={{ OnCalendar={expression} ; next_elapse=... }}"
            ));
            assert_eq!(hours, [false; 24]);
        }
    }
}
