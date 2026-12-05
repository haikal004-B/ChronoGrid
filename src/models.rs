use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum JobSource {
    Cron,
    Systemd,
    Launchd,
    TaskScheduler,
    Demo,
}

impl JobSource {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Cron => "CRON",
            Self::Systemd => "SYSTEMD",
            Self::Launchd => "LAUNCHD",
            Self::TaskScheduler => "TASK SCHEDULER",
            Self::Demo => "DEMO",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ScheduledJob {
    pub id: String,
    pub name: String,
    pub source: JobSource,
    pub schedule_expr: String,
    pub next_run: String,
    pub last_status: String,
    pub command: String,
    pub active_hours: [bool; 24],
    pub details: String,
}
