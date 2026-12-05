use crate::models::{JobSource, ScheduledJob};

#[cfg(any(target_os = "windows", test))]
mod task_csv;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

pub fn collect_jobs(demo_mode: bool) -> Vec<ScheduledJob> {
    if demo_mode {
        return demo_jobs();
    }

    #[cfg(target_os = "linux")]
    {
        linux::collect_jobs()
    }
    #[cfg(target_os = "macos")]
    {
        macos::collect_jobs()
    }
    #[cfg(target_os = "windows")]
    {
        windows::collect_jobs()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        Vec::new()
    }
}

pub fn fetch_job_details(job: &ScheduledJob) -> String {
    match job.source {
        JobSource::Demo => job.details.clone(),
        #[cfg(target_os = "linux")]
        JobSource::Cron | JobSource::Systemd => linux::fetch_job_details(job),
        #[cfg(target_os = "macos")]
        JobSource::Launchd => macos::fetch_job_details(job),
        #[cfg(target_os = "windows")]
        JobSource::TaskScheduler => windows::fetch_job_details(job),
        _ => job.details.clone(),
    }
}

pub fn execute_job(job: &ScheduledJob) -> Result<(), String> {
    if job.source == JobSource::Demo {
        return Err("Manual execution is disabled in demo mode.".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        linux::execute_job(job)
    }
    #[cfg(target_os = "macos")]
    {
        macos::execute_job(job)
    }
    #[cfg(target_os = "windows")]
    {
        windows::execute_job(job)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        Err("Manual execution is unsupported on this operating system.".to_string())
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn run_request(command: &mut std::process::Command) -> Result<(), String> {
    let output = command
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let message = format!(
        "{} {}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    Err(format!(
        "{}: {}",
        output.status,
        message.split_whitespace().collect::<Vec<_>>().join(" ")
    ))
}

fn demo_jobs() -> Vec<ScheduledJob> {
    let rows = [
        (
            "db-backup",
            "Database backup",
            "0 2,14 * * *",
            "02:00",
            "pg_dump app_db",
            &[2, 14][..],
        ),
        (
            "cloud-sync",
            "Cloud sync",
            "*/30 * * * *",
            "Every 30 min",
            "rclone sync ~/Documents remote:Documents",
            &[
                0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22,
                23,
            ][..],
        ),
        (
            "log-rotate",
            "Log rotation",
            "0 0 * * *",
            "00:00",
            "logrotate /etc/logrotate.conf",
            &[0][..],
        ),
        (
            "cache-clean",
            "Cache cleanup",
            "15 3 * * 0",
            "Sun 03:15",
            "find ~/.cache -type f -mtime +14 -delete",
            &[3][..],
        ),
        (
            "report-build",
            "Daily report",
            "0 8 * * 1-5",
            "Weekdays 08:00",
            "./bin/build-report",
            &[8][..],
        ),
        (
            "package-index",
            "Package index refresh",
            "0 2 * * *",
            "02:00",
            "apt-get update",
            &[2][..],
        ),
        (
            "metrics-push",
            "Metrics upload",
            "*/15 * * * *",
            "Every 15 min",
            "./bin/push-metrics",
            &[
                0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22,
                23,
            ][..],
        ),
        (
            "temp-clean",
            "Temporary file cleanup",
            "30 2 * * *",
            "02:30",
            "./bin/clean-temp",
            &[2][..],
        ),
    ];

    rows.iter()
        .map(|(id, name, schedule, next, command, hours)| ScheduledJob {
            id: (*id).to_string(),
            name: (*name).to_string(),
            source: JobSource::Demo,
            schedule_expr: (*schedule).to_string(),
            next_run: (*next).to_string(),
            last_status: "sample".to_string(),
            command: (*command).to_string(),
            active_hours: hours_array(hours),
            details: format!("Demo entry. No command is executed.\n\nCommand: {command}"),
        })
        .collect()
}

pub(crate) fn hours_array(hours: &[u8]) -> [bool; 24] {
    let mut active = [false; 24];
    for hour in hours.iter().copied().filter(|hour| *hour < 24) {
        active[usize::from(hour)] = true;
    }
    active
}

#[cfg(test)]
mod tests {
    use super::{demo_jobs, execute_job, hours_array};

    #[test]
    fn demo_contains_eight_jobs_and_visible_collisions() {
        let jobs = demo_jobs();
        assert_eq!(jobs.len(), 8);
        assert!(jobs.iter().filter(|job| job.active_hours[2]).count() >= 3);
    }

    #[test]
    fn hours_array_ignores_out_of_range_values() {
        let active = hours_array(&[0, 23, 24]);
        assert!(active[0]);
        assert!(active[23]);
        assert!(!active[1]);
    }

    #[test]
    fn demo_jobs_cannot_execute() {
        for job in demo_jobs() {
            assert!(execute_job(&job).is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn run_request_reports_command_rejection() {
        let error = super::run_request(
            std::process::Command::new("sh").args(["-c", "printf 'permission denied' >&2; exit 7"]),
        )
        .expect_err("rejected request");
        assert!(error.contains("permission denied"));
        assert!(error.contains('7'));
    }
}
