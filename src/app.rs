use crate::config::{AppPaths, Config};
use crate::history::{Comparisons, History, SessionRecord};
use crate::input::TapKey;
use crate::metrics::StreamType;
use crate::session::{RegisterResult, Session};
use anyhow::{Context, Result};
use chrono::Local;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::fs;
use std::time::{Duration, Instant};

const TAP_PRESETS: [usize; 3] = [100, 200, 500];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Session,
    History,
    Trends,
    Settings,
}

impl Tab {
    pub const ALL: [Self; 4] = [Self::Session, Self::History, Self::Trends, Self::Settings];
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0)
    }
    fn cycle(self, backwards: bool) -> Self {
        Self::ALL[if backwards {
            (self.index() + 3) % 4
        } else {
            (self.index() + 1) % 4
        }]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Setup,
    Armed,
    Active,
    Results,
    History,
    HistoryDetail,
    Trends,
    Settings,
    Help,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureTarget {
    Left,
    Right,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    CancelSession,
    DeleteSession,
    ClearHistory,
    ResetSettings,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrendRange {
    Ten,
    TwentyFive,
    Fifty,
    All,
}

impl TrendRange {
    pub fn limit(self) -> Option<usize> {
        match self {
            Self::Ten => Some(10),
            Self::TwentyFive => Some(25),
            Self::Fifty => Some(50),
            Self::All => None,
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Ten => Self::TwentyFive,
            Self::TwentyFive => Self::Fifty,
            Self::Fifty => Self::All,
            Self::All => Self::Ten,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrendMode {
    All,
    Free,
    Strict,
}
impl TrendMode {
    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Free,
            Self::Free => Self::Strict,
            Self::Strict => Self::All,
        }
    }
}

pub struct ResultView {
    pub record: SessionRecord,
    pub comparisons: Comparisons,
    pub bpm_pb: bool,
    pub ur_pb: bool,
}

pub struct App {
    pub screen: Screen,
    pub previous_screen: Screen,
    pub active_tab: Tab,
    pub config: Config,
    pub history: History,
    pub tap_count: usize,
    pub stream_type: StreamType,
    pub strict_alternation: bool,
    pub setup_control: usize,
    pub settings_row: usize,
    pub history_selected: usize,
    pub trend_range: TrendRange,
    pub trend_mode: TrendMode,
    pub custom_input: Option<String>,
    pub custom_error: Option<String>,
    pub capture_target: Option<CaptureTarget>,
    pub dialog: Option<Dialog>,
    pub session: Option<Session>,
    pub result: Option<ResultView>,
    pub status: Option<(String, Instant)>,
    pub keyboard_enhanced: bool,
    pub should_quit: bool,
    paths: AppPaths,
}

impl App {
    pub fn load() -> Result<Self> {
        let paths = AppPaths::discover()?;
        let config = if paths.config.exists() {
            Config::load(&paths.config)?
        } else {
            let value = Config::default();
            value.save(&paths.config)?;
            value
        };
        let history = History::load(&paths.history)?;
        Ok(Self {
            screen: Screen::Setup,
            previous_screen: Screen::Setup,
            active_tab: Tab::Session,
            tap_count: config.default_tap_count,
            stream_type: config.default_stream_type,
            strict_alternation: config.default_strict_alternation,
            config,
            history,
            setup_control: 0,
            settings_row: 0,
            history_selected: 0,
            trend_range: TrendRange::TwentyFive,
            trend_mode: TrendMode::All,
            custom_input: None,
            custom_error: None,
            capture_target: None,
            dialog: None,
            session: None,
            result: None,
            status: None,
            keyboard_enhanced: false,
            should_quit: false,
            paths,
        })
    }

    pub fn handle_key(&mut self, key: KeyEvent, now: Instant) -> Result<()> {
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return Ok(());
        }
        let code = normalize(key.code);
        if self.dialog.is_some() {
            return self.handle_dialog(code, now);
        }
        if self.capture_target.is_some() {
            return self.handle_capture(code, now);
        }
        if self.custom_input.is_some() {
            return self.handle_custom(code);
        }
        if code == KeyCode::Char('?') && !matches!(self.screen, Screen::Armed | Screen::Active) {
            self.previous_screen = self.screen;
            self.screen = Screen::Help;
            return Ok(());
        }
        if self.screen == Screen::Help {
            if matches!(code, KeyCode::Esc | KeyCode::Char('?') | KeyCode::Enter) {
                self.screen = self.previous_screen;
            }
            return Ok(());
        }
        if !matches!(self.screen, Screen::Armed | Screen::Active)
            && matches!(code, KeyCode::Tab | KeyCode::BackTab)
        {
            self.switch_tab(self.active_tab.cycle(code == KeyCode::BackTab));
            return Ok(());
        }
        match self.screen {
            Screen::Setup => self.handle_setup(code),
            Screen::Armed | Screen::Active => self.handle_session(code, now),
            Screen::Results => self.handle_results(code),
            Screen::History => self.handle_history(code),
            Screen::HistoryDetail => self.handle_history_detail(code),
            Screen::Trends => self.handle_trends(code),
            Screen::Settings => self.handle_settings(code, now),
            Screen::Help => Ok(()),
        }
    }

    fn switch_tab(&mut self, tab: Tab) {
        self.active_tab = tab;
        self.screen = match tab {
            Tab::Session => Screen::Setup,
            Tab::History => Screen::History,
            Tab::Trends => Screen::Trends,
            Tab::Settings => Screen::Settings,
        };
    }

    fn handle_setup(&mut self, code: KeyCode) -> Result<()> {
        match code {
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            KeyCode::Up | KeyCode::Char('k') => self.adjust_setup(true),
            KeyCode::Down | KeyCode::Char('j') => self.adjust_setup(false),
            KeyCode::Left | KeyCode::Char('h') => {
                self.setup_control = self.setup_control.saturating_sub(1)
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.setup_control = (self.setup_control + 1).min(2)
            }
            KeyCode::Char('c') => {
                self.custom_input = Some(String::new());
                self.custom_error = None;
            }
            KeyCode::Enter | KeyCode::Char(' ') => self.arm(),
            _ => {}
        }
        Ok(())
    }

    fn adjust_setup(&mut self, forward: bool) {
        match self.setup_control {
            0 => {
                let index = TAP_PRESETS
                    .iter()
                    .position(|value| *value == self.tap_count);
                self.tap_count = match (index, forward) {
                    (Some(index), true) => TAP_PRESETS[(index + 1) % TAP_PRESETS.len()],
                    (Some(0), false) | (None, false) => TAP_PRESETS[2],
                    (Some(index), false) => TAP_PRESETS[index - 1],
                    (None, true) => TAP_PRESETS[0],
                };
            }
            1 => {
                self.stream_type = if forward {
                    self.stream_type.next()
                } else {
                    self.stream_type.previous()
                }
            }
            2 => self.strict_alternation = !self.strict_alternation,
            _ => {}
        }
    }

    fn arm(&mut self) {
        self.session = Some(Session::new(
            self.tap_count,
            self.stream_type,
            self.strict_alternation,
            self.config.left_key,
            self.config.right_key,
        ));
        self.screen = Screen::Armed;
        self.status = None;
    }

    fn handle_session(&mut self, code: KeyCode, now: Instant) -> Result<()> {
        if code == KeyCode::Esc {
            if self.session.as_ref().is_some_and(Session::has_started) {
                self.dialog = Some(Dialog::CancelSession);
            } else {
                self.cancel();
            }
            return Ok(());
        }
        if self.session.as_ref().is_some_and(Session::is_complete) {
            return self.finish();
        }
        let session = self.session.as_mut().context("session state was missing")?;
        if matches!(session.register(code, now), RegisterResult::Accepted(_)) {
            self.screen = Screen::Active;
            if session.is_complete() {
                self.finish()?;
            }
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        let session = self
            .session
            .as_ref()
            .context("completed session state was missing")?;
        let comparisons = self
            .history
            .comparisons(session.stream_type, session.strict_alternation);
        let record = SessionRecord::from_session(session, Local::now())
            .context("session did not contain enough timing data")?;
        let bpm_pb = comparisons.best_bpm.is_none_or(|best| record.bpm > best);
        let ur_pb = record.completed_taps >= 20
            && record
                .interval_ur
                .is_some_and(|ur| comparisons.best_ur.is_none_or(|best| ur < best));
        let mut updated_history = self.history.clone();
        updated_history.push(record.clone());
        updated_history.save(&self.paths.history)?;
        self.history = updated_history;
        self.result = Some(ResultView {
            record,
            comparisons,
            bpm_pb,
            ur_pb,
        });
        self.screen = Screen::Results;
        Ok(())
    }

    fn handle_results(&mut self, code: KeyCode) -> Result<()> {
        match code {
            KeyCode::Char('r') => self.arm(),
            KeyCode::Enter => {
                self.active_tab = Tab::History;
                self.history_selected = 0;
                self.screen = Screen::HistoryDetail;
            }
            KeyCode::Esc => self.screen = Screen::Setup,
            KeyCode::Char('q') => self.should_quit = true,
            _ => {}
        }
        Ok(())
    }

    fn handle_history(&mut self, code: KeyCode) -> Result<()> {
        let max = self.history.sessions().len().saturating_sub(1);
        match code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.history_selected = self.history_selected.saturating_sub(1)
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.history_selected = (self.history_selected + 1).min(max)
            }
            KeyCode::Home => self.history_selected = 0,
            KeyCode::End => self.history_selected = max,
            KeyCode::Enter => self.screen = Screen::HistoryDetail,
            KeyCode::Esc => self.switch_tab(Tab::Session),
            _ => {}
        }
        Ok(())
    }

    fn handle_history_detail(&mut self, code: KeyCode) -> Result<()> {
        match code {
            KeyCode::Esc => self.screen = Screen::History,
            KeyCode::Char('d') => self.dialog = Some(Dialog::DeleteSession),
            KeyCode::Up | KeyCode::Char('k') => {
                self.history_selected = self.history_selected.saturating_sub(1);
                self.screen = Screen::History;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.history_selected = (self.history_selected + 1)
                    .min(self.history.sessions().len().saturating_sub(1));
                self.screen = Screen::History;
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_trends(&mut self, code: KeyCode) -> Result<()> {
        match code {
            KeyCode::Left | KeyCode::Right | KeyCode::Char('w') => {
                self.trend_range = self.trend_range.next()
            }
            KeyCode::Char('m') => self.trend_mode = self.trend_mode.next(),
            KeyCode::Esc => self.switch_tab(Tab::Session),
            _ => {}
        }
        Ok(())
    }

    fn handle_settings(&mut self, code: KeyCode, now: Instant) -> Result<()> {
        let previous = self.config.clone();
        let mut changed = false;
        match code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.settings_row = self.settings_row.saturating_sub(1)
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.settings_row = (self.settings_row + 1).min(5)
            }
            KeyCode::Enter => match self.settings_row {
                0 => self.capture_target = Some(CaptureTarget::Left),
                1 => self.capture_target = Some(CaptureTarget::Right),
                2 => self.custom_input = Some(String::new()),
                _ => {}
            },
            KeyCode::Left | KeyCode::Right if self.settings_row == 3 => {
                self.config.default_stream_type = if code == KeyCode::Right {
                    self.config.default_stream_type.next()
                } else {
                    self.config.default_stream_type.previous()
                };
                changed = true;
            }
            KeyCode::Left | KeyCode::Right if self.settings_row == 4 => {
                self.config.default_strict_alternation = !self.config.default_strict_alternation;
                changed = true;
            }
            KeyCode::Left | KeyCode::Right if self.settings_row == 5 => {
                self.config.chart_glyphs = self.config.chart_glyphs.next();
                changed = true;
            }
            KeyCode::Char('c') => self.dialog = Some(Dialog::ClearHistory),
            KeyCode::Char('r') => self.dialog = Some(Dialog::ResetSettings),
            KeyCode::Esc => self.switch_tab(Tab::Session),
            _ => {}
        }
        if changed {
            if let Err(error) = self.config.save(&self.paths.config) {
                self.config = previous;
                return Err(error);
            }
            self.tap_count = self.config.default_tap_count;
            self.stream_type = self.config.default_stream_type;
            self.strict_alternation = self.config.default_strict_alternation;
            self.set_status("Settings saved", now);
        }
        Ok(())
    }

    fn handle_capture(&mut self, code: KeyCode, now: Instant) -> Result<()> {
        if code == KeyCode::Esc {
            self.capture_target = None;
            return Ok(());
        }
        let Some(key) = TapKey::from_key_code(code) else {
            self.set_status("Unsupported key", now);
            return Ok(());
        };
        let target = self.capture_target.context("capture target was missing")?;
        let other = if target == CaptureTarget::Left {
            self.config.right_key
        } else {
            self.config.left_key
        };
        if key == other {
            self.set_status("Keys must be different", now);
            return Ok(());
        }
        let mut updated = self.config.clone();
        if target == CaptureTarget::Left {
            updated.left_key = key
        } else {
            updated.right_key = key
        }
        updated.save(&self.paths.config)?;
        self.config = updated;
        self.capture_target = None;
        self.set_status("Key saved", now);
        Ok(())
    }

    fn handle_custom(&mut self, code: KeyCode) -> Result<()> {
        match code {
            KeyCode::Esc => {
                self.custom_input = None;
                self.custom_error = None;
            }
            KeyCode::Backspace => {
                self.custom_input
                    .as_mut()
                    .expect("custom input exists")
                    .pop();
            }
            KeyCode::Char(value)
                if value.is_ascii_digit()
                    && self
                        .custom_input
                        .as_ref()
                        .is_some_and(|input| input.len() < 6) =>
            {
                self.custom_input
                    .as_mut()
                    .expect("custom input exists")
                    .push(value)
            }
            KeyCode::Enter => {
                let input = self.custom_input.as_ref().expect("custom input exists");
                match input.parse::<usize>() {
                    Ok(value) if (2..=100_000).contains(&value) => {
                        let mut updated = self.config.clone();
                        updated.default_tap_count = value;
                        updated.save(&self.paths.config)?;
                        self.config = updated;
                        self.tap_count = value;
                        self.custom_input = None;
                        self.custom_error = None;
                    }
                    _ => self.custom_error = Some("Enter a tap count from 2 to 100000".into()),
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_dialog(&mut self, code: KeyCode, now: Instant) -> Result<()> {
        if matches!(code, KeyCode::Char('n') | KeyCode::Esc) {
            self.dialog = None;
            return Ok(());
        }
        if code != KeyCode::Char('y') && code != KeyCode::Enter {
            return Ok(());
        }
        match self.dialog.take().expect("dialog exists") {
            Dialog::CancelSession => self.cancel(),
            Dialog::DeleteSession => {
                let mut updated_history = self.history.clone();
                updated_history.remove_newest_first(self.history_selected);
                updated_history.save(&self.paths.history)?;
                self.history = updated_history;
                self.history_selected = self
                    .history_selected
                    .min(self.history.sessions().len().saturating_sub(1));
                self.screen = Screen::History;
                self.set_status("Session deleted", now);
            }
            Dialog::ClearHistory => {
                let updated_history = History::default();
                updated_history.save(&self.paths.history)?;
                self.history = updated_history;
                self.set_status("History cleared", now);
            }
            Dialog::ResetSettings => {
                let updated = Config::default();
                updated.save(&self.paths.config)?;
                self.config = updated;
                self.tap_count = self.config.default_tap_count;
                self.stream_type = self.config.default_stream_type;
                self.strict_alternation = self.config.default_strict_alternation;
                self.set_status("Settings reset", now);
            }
        }
        Ok(())
    }

    fn cancel(&mut self) {
        self.session = None;
        self.screen = Screen::Setup;
        self.status = Some(("Session cancelled".into(), Instant::now()));
    }
    fn set_status(&mut self, text: &str, now: Instant) {
        self.status = Some((text.into(), now + Duration::from_secs(3)));
    }
    pub fn visible_status(&self, now: Instant) -> Option<&str> {
        self.status
            .as_ref()
            .filter(|(_, expires)| *expires > now)
            .map(|(text, _)| text.as_str())
    }
    pub fn selected_record(&self) -> Option<&SessionRecord> {
        self.history
            .sessions()
            .iter()
            .rev()
            .nth(self.history_selected)
    }
    pub fn ensure_data_parent(&self) -> Result<()> {
        if let Some(parent) = self.paths.history.parent() {
            fs::create_dir_all(parent)?;
        }
        Ok(())
    }
}

fn normalize(code: KeyCode) -> KeyCode {
    match code {
        KeyCode::Char(value) if value.is_ascii_alphabetic() => {
            KeyCode::Char(value.to_ascii_lowercase())
        }
        other => other,
    }
}

#[cfg(test)]
impl App {
    pub fn test_app() -> Self {
        let directory = tempfile::tempdir().unwrap().keep();
        let config = Config::default();
        Self {
            screen: Screen::Setup,
            previous_screen: Screen::Setup,
            active_tab: Tab::Session,
            config: config.clone(),
            history: History::default(),
            tap_count: config.default_tap_count,
            stream_type: config.default_stream_type,
            strict_alternation: config.default_strict_alternation,
            setup_control: 0,
            settings_row: 0,
            history_selected: 0,
            trend_range: TrendRange::TwentyFive,
            trend_mode: TrendMode::All,
            custom_input: None,
            custom_error: None,
            capture_target: None,
            dialog: None,
            session: None,
            result: None,
            status: None,
            keyboard_enhanced: true,
            should_quit: false,
            paths: AppPaths {
                config: directory.join("config.toml"),
                history: directory.join("history.json"),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEvent, KeyModifiers};

    fn press(app: &mut App, code: KeyCode) {
        app.handle_key(KeyEvent::new(code, KeyModifiers::NONE), Instant::now())
            .unwrap();
    }

    #[test]
    fn setup_up_down_changes_the_focused_value() {
        let mut app = App::test_app();
        app.tap_count = 100;
        press(&mut app, KeyCode::Up);
        assert_eq!(app.tap_count, 200);
        press(&mut app, KeyCode::Char('k'));
        assert_eq!(app.tap_count, 500);
        press(&mut app, KeyCode::Down);
        assert_eq!(app.tap_count, 200);
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.tap_count, 100);
        assert_eq!(app.setup_control, 0);
    }

    #[test]
    fn setup_left_right_moves_focus_between_the_three_controls() {
        let mut app = App::test_app();
        press(&mut app, KeyCode::Left);
        assert_eq!(app.setup_control, 0);
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.setup_control, 2);
        press(&mut app, KeyCode::Right);
        assert_eq!(app.setup_control, 2);
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(app.setup_control, 1);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.screen, Screen::Armed);
    }

    #[test]
    fn control_modified_tapping_keys_are_ignored() {
        let mut app = App::test_app();
        app.config.left_key = TapKey::Char('c');
        app.arm();
        let event = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        app.handle_key(event, Instant::now()).unwrap();
        assert_eq!(app.session.as_ref().unwrap().tap_count(), 0);
        assert_eq!(app.screen, Screen::Armed);
    }

    #[test]
    fn settings_changes_update_pending_session_values() {
        let mut app = App::test_app();
        app.screen = Screen::Settings;
        app.settings_row = 3;
        app.handle_key(
            KeyEvent::new(KeyCode::Right, KeyModifiers::NONE),
            Instant::now(),
        )
        .unwrap();
        assert_eq!(app.stream_type, app.config.default_stream_type);
        app.settings_row = 4;
        app.handle_key(
            KeyEvent::new(KeyCode::Right, KeyModifiers::NONE),
            Instant::now(),
        )
        .unwrap();
        assert_eq!(
            app.strict_alternation,
            app.config.default_strict_alternation
        );
    }

    #[test]
    fn completed_session_does_not_accept_extra_taps() {
        let mut session = Session::new(
            2,
            StreamType::Quarter,
            false,
            TapKey::Char('z'),
            TapKey::Char('x'),
        );
        let start = Instant::now();
        session.register(KeyCode::Char('z'), start);
        session.register(KeyCode::Char('x'), start + Duration::from_millis(50));
        assert_eq!(
            session.register(KeyCode::Char('z'), start + Duration::from_millis(100)),
            RegisterResult::Ignored
        );
        assert_eq!(session.tap_count(), 2);
    }

    #[test]
    fn failed_session_save_does_not_mutate_history_or_result() {
        let mut app = App::test_app();
        let directory = tempfile::tempdir().unwrap();
        app.paths.history = directory.path().to_path_buf();
        let mut session = Session::new(
            2,
            StreamType::Quarter,
            false,
            TapKey::Char('z'),
            TapKey::Char('x'),
        );
        let start = Instant::now();
        session.register(KeyCode::Char('z'), start);
        session.register(KeyCode::Char('x'), start + Duration::from_millis(50));
        app.session = Some(session);
        assert!(app.finish().is_err());
        assert!(app.history.sessions().is_empty());
        assert!(app.result.is_none());
        assert_eq!(app.session.as_ref().unwrap().tap_count(), 2);
    }
}
