# ChronoGrid development rules

- Keep Linux, macOS, and Windows builds supported from one Rust codebase. Isolate operating-system commands and APIs with `#[cfg(target_os = "...")]`.
- Use Rust terminal libraries `ratatui` and `crossterm`; do not add external C libraries.
- Keep the TUI dense, sharp, and functional. Never use emoji. Use `BorderType::Plain`, a dark monochrome palette, minimal accents, and keyboard controls.
- Handle unavailable schedules, command failures, and restricted permissions with `Result` and `Option`. Do not use risky `.unwrap()` calls.
- Do not execute demo commands. Require explicit confirmation before manually starting a real scheduled job.
