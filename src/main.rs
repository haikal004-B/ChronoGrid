mod collector;
mod models;
mod ui;

use std::error::Error;
use std::io::{self, Stdout};
use std::sync::mpsc;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

struct TerminalSession {
    terminal: Terminal<CrosstermBackend<Stdout>>,
}

impl TerminalSession {
    fn new() -> Result<Self, Box<dyn Error>> {
        terminal::enable_raw_mode()?;
        let mut stdout = io::stdout();
        if let Err(error) = execute!(stdout, EnterAlternateScreen) {
            let _ = terminal::disable_raw_mode();
            let _ = execute!(stdout, LeaveAlternateScreen);
            return Err(Box::new(error));
        }
        let backend = CrosstermBackend::new(stdout);
        let terminal = match Terminal::new(backend) {
            Ok(terminal) => terminal,
            Err(error) => {
                let _ = terminal::disable_raw_mode();
                let _ = execute!(io::stdout(), LeaveAlternateScreen);
                return Err(Box::new(error));
            }
        };
        Ok(Self { terminal })
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
        let _ = execute!(self.terminal.backend_mut(), LeaveAlternateScreen);
        let _ = self.terminal.show_cursor();
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let demo_mode = std::env::args().skip(1).any(|arg| arg == "--demo");
    let jobs = collector::collect_jobs(demo_mode);
    let mut app = ui::App::new(jobs, demo_mode);
    let mut session = TerminalSession::new()?;
    let (run_sender, run_receiver) = mpsc::channel();
    let mut run_pending = false;

    loop {
        if let Ok(result) = run_receiver.try_recv() {
            run_pending = false;
            app.status_message = match result {
                Ok(()) => "Run request accepted; job completion is not tracked.".to_string(),
                Err(error) => format!("Run failed: {error}"),
            };
        }
        session.terminal.draw(|frame| ui::draw(frame, &mut app))?;
        if !event::poll(Duration::from_millis(200))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            break;
        }

        if app.confirm_manual {
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    app.confirm_manual = false;
                    if let Some(job) = app.selected_job().cloned() {
                        let sender = run_sender.clone();
                        run_pending = true;
                        app.status_message = "Submitting run request...".to_string();
                        std::thread::spawn(move || {
                            let _ = sender.send(collector::execute_job(&job));
                        });
                    }
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    app.confirm_manual = false
                }
                _ => {}
            }
            continue;
        }

        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => break,
            KeyCode::Char('j') | KeyCode::Down => app.move_selection(1),
            KeyCode::Char('k') | KeyCode::Up => app.move_selection(-1),
            KeyCode::Enter => {
                if let Some(job) = app.selected_job().cloned() {
                    app.details = collector::fetch_job_details(&job);
                    app.detail_scroll = 0;
                    app.status_message = format!("Loaded details: {}", job.name);
                }
            }
            KeyCode::Char('R') => app.reload(),
            KeyCode::Char('r') if !run_pending && app.selected_job().is_some() => {
                app.confirm_manual = true
            }
            KeyCode::PageDown => app.detail_scroll = app.detail_scroll.saturating_add(5),
            KeyCode::PageUp => app.detail_scroll = app.detail_scroll.saturating_sub(5),
            _ => {}
        }
    }
    Ok(())
}
