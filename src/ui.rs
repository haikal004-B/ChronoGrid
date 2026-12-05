use chrono::{Local, Timelike};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{
    Block, BorderType, Borders, Cell, Clear, Paragraph, Row, Table, TableState, Wrap,
};
use ratatui::{Frame, widgets::Widget};

use crate::models::ScheduledJob;

pub struct App {
    pub jobs: Vec<ScheduledJob>,
    pub selected: usize,
    pub details: String,
    pub detail_scroll: u16,
    pub demo_mode: bool,
    pub confirm_manual: bool,
    pub status_message: String,
    pub table_state: TableState,
}

impl App {
    pub fn new(jobs: Vec<ScheduledJob>, demo_mode: bool) -> Self {
        let mut table_state = TableState::default();
        if !jobs.is_empty() {
            table_state.select(Some(0));
        }
        Self {
            jobs,
            selected: 0,
            details: "Select a job and press Enter to load details.".to_string(),
            detail_scroll: 0,
            demo_mode,
            confirm_manual: false,
            status_message: String::new(),
            table_state,
        }
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.jobs.is_empty() {
            return;
        }
        let len = self.jobs.len() as isize;
        self.selected = (self.selected as isize + delta).rem_euclid(len) as usize;
        self.table_state.select(Some(self.selected));
        self.details = "Select a job and press Enter to load details.".to_string();
        self.detail_scroll = 0;
        self.status_message.clear();
    }

    pub fn reload(&mut self) {
        self.jobs = crate::collector::collect_jobs(self.demo_mode);
        self.selected = self.selected.min(self.jobs.len().saturating_sub(1));
        self.table_state
            .select((!self.jobs.is_empty()).then_some(self.selected));
        self.details =
            "Schedule scan complete. Press Enter to load selected job details.".to_string();
        self.detail_scroll = 0;
        self.status_message = format!("Reloaded: {} jobs", self.jobs.len());
    }

    pub fn selected_job(&self) -> Option<&ScheduledJob> {
        self.jobs.get(self.selected)
    }
}

pub fn draw(frame: &mut Frame<'_>, app: &mut App) {
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(45),
            Constraint::Percentage(53),
            Constraint::Length(1),
        ])
        .split(frame.area());
    draw_matrix(frame, root[0], app);
    let bottom = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(root[1]);
    draw_table(frame, bottom[0], app);
    draw_inspector(frame, bottom[1], app);
    draw_footer(frame, root[2], app);
    if app.confirm_manual {
        draw_confirmation(frame, app);
    }
}

fn panel(title: &'static str) -> Block<'static> {
    Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(Style::default().fg(Color::DarkGray))
        .style(Style::default().bg(Color::Black).fg(Color::Gray))
}

fn draw_matrix(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let current_hour = Local::now().hour() as usize;
    let mut lines = Vec::with_capacity(app.jobs.len() + 2);
    let mut header = vec![Span::styled(
        format!("{:<28}", "JOB"),
        Style::default()
            .fg(Color::Gray)
            .add_modifier(Modifier::BOLD),
    )];
    for hour in 0..24 {
        let style = if hour == current_hour {
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        header.push(Span::styled(format!("{hour:02}"), style));
    }
    lines.push(Line::from(header));

    let mut density = vec![Span::styled(
        format!("{:<28}", "JOBS / HOUR"),
        Style::default().fg(Color::DarkGray),
    )];
    for hour in 0..24 {
        let count = app.jobs.iter().filter(|job| job.active_hours[hour]).count();
        let style = if count >= 2 {
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
        } else if hour == current_hour {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        density.push(Span::styled(format!("{count:02}"), style));
    }
    lines.push(Line::from(density));

    let visible_jobs = usize::from(area.height.saturating_sub(4));
    let first_job = app.selected.saturating_sub(visible_jobs.saturating_sub(1));
    for (index, job) in app
        .jobs
        .iter()
        .enumerate()
        .skip(first_job)
        .take(visible_jobs)
    {
        let selected_style = if index == app.selected {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Gray)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        };
        let mut spans = vec![Span::styled(
            format!("{:<28}", truncate(&job.name, 28)),
            selected_style,
        )];
        for (hour, active) in job.active_hours.iter().copied().enumerate() {
            let symbol = if active { "▪ " } else { "· " };
            let style = if index == app.selected {
                selected_style
            } else if hour == current_hour {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else if active {
                Style::default().fg(Color::White)
            } else {
                Style::default().fg(Color::DarkGray)
            };
            spans.push(Span::styled(symbol, style));
        }
        lines.push(Line::from(spans));
    }
    Paragraph::new(Text::from(lines))
        .block(panel("24-HOUR EXECUTION MATRIX"))
        .render(area, frame.buffer_mut());
}

fn draw_table(frame: &mut Frame<'_>, area: Rect, app: &mut App) {
    let header = Row::new(["SOURCE", "JOB NAME", "SCHEDULE", "NEXT RUN", "STATUS"]).style(
        Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD),
    );
    let rows = app.jobs.iter().map(|job| {
        Row::new([
            Cell::from(job.source.label()),
            Cell::from(job.name.as_str()),
            Cell::from(job.schedule_expr.as_str()),
            Cell::from(job.next_run.as_str()),
            Cell::from(job.last_status.as_str()),
        ])
    });
    let widths = [
        Constraint::Percentage(14),
        Constraint::Percentage(37),
        Constraint::Percentage(14),
        Constraint::Percentage(19),
        Constraint::Percentage(16),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .block(panel("SCHEDULED JOBS"))
        .row_highlight_style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::Gray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    frame.render_stateful_widget(table, area, &mut app.table_state);
}

fn draw_inspector(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let mut lines = Vec::new();
    if let Some(job) = app.selected_job() {
        lines.push(Line::from(vec![
            Span::styled("JOB ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                job.name.as_str(),
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
        ]));
        lines.push(Line::from(format!("SOURCE   {}", job.source.label())));
        lines.push(Line::from(format!("SCHEDULE {}", job.schedule_expr)));
        lines.push(Line::from(format!("NEXT RUN {}", job.next_run)));
        lines.push(Line::from(Span::styled(
            "COMMAND",
            Style::default()
                .fg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(job.command.as_str()));
        lines.push(Line::from(""));
    } else {
        lines.push(Line::from("No scheduled jobs found."));
    }
    lines.extend(app.details.lines().map(Line::from));
    Paragraph::new(Text::from(lines))
        .block(panel("COMMAND / LOG INSPECTOR"))
        .wrap(Wrap { trim: false })
        .scroll((app.detail_scroll, 0))
        .render(area, frame.buffer_mut());
}

fn draw_footer(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let collisions = (0..24)
        .filter(|hour| {
            app.jobs
                .iter()
                .filter(|job| job.active_hours[*hour])
                .count()
                >= 2
        })
        .count();
    let os = if cfg!(target_os = "linux") {
        "LINUX"
    } else if cfg!(target_os = "macos") {
        "MACOS"
    } else if cfg!(target_os = "windows") {
        "WINDOWS"
    } else {
        "OTHER"
    };
    let keys = "[j/k] Navigate [Enter] Load details [r] Run [R] Reload [q] Quit";
    let message = if app.status_message.is_empty() {
        keys.to_string()
    } else {
        format!("{}  |  {}", app.status_message, keys)
    };
    let status = Line::from(vec![
        Span::styled(
            format!(" OS: {os} "),
            Style::default()
                .fg(Color::White)
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(
            " Jobs: {}  Colliding hours: {}  ",
            app.jobs.len(),
            collisions
        )),
        Span::styled(message, Style::default().fg(Color::Gray)),
    ]);
    Paragraph::new(status).render(area, frame.buffer_mut());
}

fn draw_confirmation(frame: &mut Frame<'_>, app: &App) {
    let area = centered_rect(60, 25, frame.area());
    frame.render_widget(Clear, area);
    let selected = app
        .selected_job()
        .map(|job| job.name.as_str())
        .unwrap_or("no job selected");
    let warning = if app.demo_mode {
        "Demo commands cannot run."
    } else {
        "Uses the scheduler's configured account; cron uses your user."
    };
    let text = Paragraph::new(vec![
        Line::from(format!("Run {selected} manually?")),
        Line::from(warning),
        Line::from("[y] Confirm    [n/Esc] Cancel"),
    ])
    .alignment(ratatui::layout::Alignment::Center)
    .wrap(Wrap { trim: false })
    .block(panel("CONFIRM MANUAL RUN"));
    frame.render_widget(text, area);
}

fn centered_rect(width_percent: u16, height_percent: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - height_percent) / 2),
            Constraint::Percentage(height_percent),
            Constraint::Percentage((100 - height_percent) / 2),
        ])
        .split(area);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - width_percent) / 2),
            Constraint::Percentage(width_percent),
            Constraint::Percentage((100 - width_percent) / 2),
        ])
        .split(vertical[1])[1]
}

fn truncate(value: &str, width: usize) -> String {
    let mut chars = value.chars();
    let truncated = chars.by_ref().take(width).collect::<String>();
    if chars.next().is_some() && width > 1 {
        format!("{}…", truncated.chars().take(width - 1).collect::<String>())
    } else {
        truncated
    }
}

#[cfg(test)]
mod tests {
    use super::{App, truncate};
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn truncates_long_labels_without_exceeding_width() {
        let value = truncate("a very long scheduled job name", 8);
        assert_eq!(value.chars().count(), 8);
        assert!(value.ends_with('…'));
    }

    #[test]
    fn selection_wraps_and_tracks_table_highlight() {
        let mut app = App::new(crate::collector::collect_jobs(true), true);
        app.details = "Logs from the previous job".to_string();
        app.move_selection(1);
        assert!(!app.details.contains("previous job"));
        assert_eq!(app.selected, 1);
        assert_eq!(app.table_state.selected(), Some(1));

        app.move_selection(-1);
        assert_eq!(app.selected, 0);
        app.move_selection(-1);
        assert_eq!(app.selected, 7);
        assert_eq!(app.table_state.selected(), Some(7));
    }

    #[test]
    fn empty_navigation_and_small_terminal_render_are_safe() {
        let mut app = App::new(Vec::new(), false);
        app.move_selection(1);
        assert!(app.selected_job().is_none());
        assert_eq!(app.table_state.selected(), None);
        for (width, height) in [(1, 1), (40, 12), (80, 24), (140, 32)] {
            let mut terminal =
                Terminal::new(TestBackend::new(width, height)).expect("test terminal");
            terminal
                .draw(|frame| super::draw(frame, &mut app))
                .expect("empty frame");
        }
    }

    #[test]
    fn confirmation_wraps_account_warning_at_eighty_columns() {
        let mut app = App::new(crate::collector::collect_jobs(true), false);
        app.confirm_manual = true;
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("test terminal");
        terminal
            .draw(|frame| super::draw(frame, &mut app))
            .expect("confirmation frame");
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(text.contains("[y] Confirm"));
        assert!(text.contains("configured account; cron"));
        assert!(text.contains("uses your user."));
    }

    #[test]
    fn matrix_scroll_keeps_selected_job_visible() {
        let mut app = App::new(crate::collector::collect_jobs(true), true);
        app.move_selection(-1);
        let mut terminal = Terminal::new(TestBackend::new(80, 20)).expect("test terminal");
        terminal
            .draw(|frame| super::draw(frame, &mut app))
            .expect("scrolled frame");
        let matrix = terminal.backend().buffer().content[..80 * 9]
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(matrix.contains("Temporary file cleanup"));
        assert_eq!(app.table_state.selected(), Some(7));
    }
}
