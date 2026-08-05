mod app;
mod config;
mod history;
mod input;
mod metrics;
mod session;
mod ui;

use anyhow::Result;
use app::App;
use crossterm::event::{
    self, DisableFocusChange, EnableFocusChange, Event, KeyCode, KeyEventKind,
    KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use crossterm::terminal::supports_keyboard_enhancement;
use std::collections::HashSet;
use std::io::stdout;
use std::time::{Duration, Instant};

fn main() -> Result<()> {
    if handle_cli_argument() {
        return Ok(());
    }
    let mut app = App::load()?;
    app.ensure_data_parent()?;
    let mut terminal = ratatui::init();
    let mut cleanup = TerminalCleanup::new();
    execute!(stdout(), EnableFocusChange)?;
    cleanup.focus_events = true;
    let enhanced_keyboard = supports_keyboard_enhancement().unwrap_or(false);
    app.keyboard_enhanced = enhanced_keyboard;
    if enhanced_keyboard {
        execute!(
            stdout(),
            PushKeyboardEnhancementFlags(
                KeyboardEnhancementFlags::REPORT_EVENT_TYPES
                    | KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES,
            )
        )?;
        cleanup.enhanced_keyboard = true;
    }
    let result = run_app(&mut terminal, &mut app, enhanced_keyboard);
    drop(cleanup);
    result
}

fn handle_cli_argument() -> bool {
    match std::env::args().nth(1).as_deref() {
        Some("--version" | "-V") => {
            println!("tiramisu {}", env!("CARGO_PKG_VERSION"));
            true
        }
        Some("--help" | "-h") => {
            println!(
                "Tiramisu {}\n\nTerminal tapping speed and consistency trainer\n\nUSAGE:\n    tiramisu\n    tiramisu --help\n    tiramisu --version",
                env!("CARGO_PKG_VERSION")
            );
            true
        }
        _ => false,
    }
}

struct TerminalCleanup {
    enhanced_keyboard: bool,
    focus_events: bool,
}

impl TerminalCleanup {
    fn new() -> Self {
        Self {
            enhanced_keyboard: false,
            focus_events: false,
        }
    }
}

impl Drop for TerminalCleanup {
    fn drop(&mut self) {
        if self.enhanced_keyboard {
            let _ = execute!(stdout(), PopKeyboardEnhancementFlags);
        }
        if self.focus_events {
            let _ = execute!(stdout(), DisableFocusChange);
        }
        ratatui::restore();
    }
}

fn run_app(
    terminal: &mut ratatui::DefaultTerminal,
    app: &mut App,
    enhanced_keyboard: bool,
) -> Result<()> {
    let mut pressed_keys = HashSet::<KeyCode>::new();
    while !app.should_quit {
        let now = Instant::now();
        terminal.draw(|frame| ui::render(frame, app, now))?;
        if event::poll(Duration::from_millis(16))? {
            match event::read()? {
                Event::Key(key)
                    if key.kind == KeyEventKind::Press
                        && (!enhanced_keyboard
                            || pressed_keys.insert(normalize_key_code(key.code))) =>
                {
                    if let Err(error) = app.handle_key(key, Instant::now()) {
                        app.status =
                            Some((error.to_string(), Instant::now() + Duration::from_secs(4)));
                    }
                }
                Event::Key(key) if key.kind == KeyEventKind::Release => {
                    pressed_keys.remove(&normalize_key_code(key.code));
                }
                Event::FocusLost => pressed_keys.clear(),
                Event::Resize(_, _) => pressed_keys.clear(),
                _ => {}
            }
        }
    }
    Ok(())
}

fn normalize_key_code(code: KeyCode) -> KeyCode {
    match code {
        KeyCode::Char(value) if value.is_ascii_alphabetic() => {
            KeyCode::Char(value.to_ascii_lowercase())
        }
        other => other,
    }
}
