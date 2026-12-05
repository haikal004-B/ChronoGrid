use std::process::Command;

use chrono::Local;

use super::task_csv::{decode_output, extract_today_hour, parse_csv_line};
use crate::models::{JobSource, ScheduledJob};

pub(super) fn collect_jobs() -> Vec<ScheduledJob> {
    let output = Command::new("schtasks")
        .args(["/query", "/fo", "CSV", "/v", "/nh"])
        .output();
    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let text = decode_output(&output.stdout);
    text.lines().filter_map(parse_task_row).collect()
}

fn parse_task_row(line: &str) -> Option<ScheduledJob> {
    let fields = parse_csv_line(line)?;
    if fields.len() < 18 {
        return None;
    }
    let name = fields.get(1)?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let next_run = fields.get(2).cloned().unwrap_or_default();
    let status = fields.get(3).cloned().unwrap_or_default();
    let command = fields.get(8).cloned().unwrap_or_default();
    let schedule = fields.get(17).cloned().unwrap_or_default();
    let mut active_hours = [false; 24];
    if let Some(hour) = extract_today_hour(&next_run, Local::now().date_naive()) {
        active_hours[hour] = true;
    }
    let details = format!(
        "Task: {name}\nNext run: {next_run}\nStatus: {status}\nSchedule: {schedule}\nCommand: {command}\nTimeline: only an unambiguous next run today; other trigger hours are unknown."
    );
    Some(ScheduledJob {
        id: name.clone(),
        name,
        source: JobSource::TaskScheduler,
        schedule_expr: schedule,
        next_run,
        last_status: status,
        command,
        active_hours,
        details,
    })
}

pub(super) fn fetch_job_details(job: &ScheduledJob) -> String {
    match Command::new("schtasks")
        .args(["/query", "/tn", &job.id, "/xml"])
        .output()
    {
        Ok(output) if output.status.success() => decode_output(&output.stdout),
        Ok(output) => format!(
            "{}\n{}",
            decode_output(&output.stdout),
            decode_output(&output.stderr)
        ),
        Err(error) => format!("Could not read task details: {error}"),
    }
}

pub(super) fn execute_job(job: &ScheduledJob) -> Result<(), String> {
    super::run_request(Command::new("schtasks").args(["/run", "/tn", &job.id]))
}
