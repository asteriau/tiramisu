use crate::config::atomic_write;
use crate::metrics::StreamType;
use crate::session::{Session, TapSide};
use anyhow::{Context, Result};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredPulse {
    pub side: TapSide,
    pub elapsed_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub timestamp: DateTime<Local>,
    pub target_taps: usize,
    pub completed_taps: usize,
    pub duration_seconds: f64,
    pub taps_per_second: f64,
    pub bpm: f64,
    pub interval_ur: Option<f64>,
    pub stream_type: StreamType,
    pub strict_alternation: bool,
    pub accepted_pulses: Vec<StoredPulse>,
    pub rejected_same_side_pulses: Vec<StoredPulse>,
    #[serde(default)]
    pub rejected_same_side_total: usize,
    pub intervals_ms: Vec<f64>,
    pub rolling_bpm: Vec<f64>,
    pub interval_deviation_ms: Vec<f64>,
}

impl SessionRecord {
    pub fn from_session(session: &Session, timestamp: DateTime<Local>) -> Option<Self> {
        let first = session.accepted_events().first()?;
        let first_at = first.at;
        let accepted_pulses = session
            .accepted_events()
            .iter()
            .map(|event| StoredPulse {
                side: event.side,
                elapsed_ms: event.at.saturating_duration_since(first_at).as_secs_f64() * 1000.0,
            })
            .collect();
        let rejected_same_side_pulses = session
            .rejected_events()
            .iter()
            .map(|event| StoredPulse {
                side: event.side,
                elapsed_ms: event.at.saturating_duration_since(first_at).as_secs_f64() * 1000.0,
            })
            .collect();
        Some(Self {
            timestamp,
            target_taps: session.target_taps,
            completed_taps: session.tap_count(),
            duration_seconds: session.measured_elapsed().as_secs_f64(),
            taps_per_second: session.taps_per_second()?,
            bpm: session.bpm()?,
            interval_ur: session.interval_ur(),
            stream_type: session.stream_type,
            strict_alternation: session.strict_alternation,
            accepted_pulses,
            rejected_same_side_pulses,
            rejected_same_side_total: session.rejected_count(),
            intervals_ms: session.intervals_ms(),
            rolling_bpm: session.rolling_bpm(),
            interval_deviation_ms: session.deviations_ms(),
        })
    }

    pub fn rejected_count(&self) -> usize {
        self.rejected_same_side_total
    }

    fn validate(&self) -> Result<()> {
        anyhow::ensure!(self.target_taps >= 2, "target_taps must be at least 2");
        anyhow::ensure!(
            self.completed_taps == self.target_taps,
            "completed_taps must equal target_taps"
        );
        anyhow::ensure!(
            self.accepted_pulses.len() == self.completed_taps,
            "accepted pulse count does not match completed_taps"
        );
        anyhow::ensure!(
            self.intervals_ms.len() == self.completed_taps.saturating_sub(1),
            "interval count does not match completed_taps"
        );
        anyhow::ensure!(
            self.rolling_bpm.len() == self.intervals_ms.len(),
            "rolling BPM trace length does not match intervals"
        );
        anyhow::ensure!(
            self.interval_deviation_ms.len() == self.intervals_ms.len(),
            "deviation trace length does not match intervals"
        );
        anyhow::ensure!(
            self.rejected_same_side_total >= self.rejected_same_side_pulses.len(),
            "rejected total is smaller than retained events"
        );
        validate_nonnegative("duration_seconds", self.duration_seconds)?;
        validate_nonnegative("taps_per_second", self.taps_per_second)?;
        validate_nonnegative("bpm", self.bpm)?;
        if let Some(value) = self.interval_ur {
            validate_nonnegative("interval_ur", value)?;
        }
        for value in &self.intervals_ms {
            validate_nonnegative("interval", *value)?;
        }
        for value in &self.rolling_bpm {
            validate_nonnegative("rolling BPM", *value)?;
        }
        for value in &self.interval_deviation_ms {
            anyhow::ensure!(
                value.is_finite(),
                "deviation trace contains a non-finite value"
            );
        }
        validate_pulses("accepted", &self.accepted_pulses, true)?;
        validate_pulses("rejected", &self.rejected_same_side_pulses, false)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HistoryFile {
    schema_version: u32,
    sessions: Vec<SessionRecord>,
}

#[derive(Debug, Clone, Default)]
pub struct History {
    sessions: Vec<SessionRecord>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Statistics {
    pub highest_bpm: Option<f64>,
    pub best_ur: Option<f64>,
    pub highest_tps: Option<f64>,
    pub average_bpm: Option<f64>,
    pub average_ur: Option<f64>,
    pub total_sessions: usize,
    pub total_taps: usize,
    pub total_seconds: f64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Comparisons {
    pub previous_bpm: Option<f64>,
    pub previous_ur: Option<f64>,
    pub best_bpm: Option<f64>,
    pub best_ur: Option<f64>,
    pub rolling_bpm: Option<f64>,
    pub rolling_ur: Option<f64>,
}

impl History {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let contents = fs::read_to_string(path)
            .with_context(|| format!("failed to read history at {}", path.display()))?;
        let mut file: HistoryFile = serde_json::from_str(&contents).with_context(|| {
            format!(
                "invalid history at {}; the file was left unchanged",
                path.display()
            )
        })?;
        anyhow::ensure!(
            matches!(file.schema_version, 2 | 3),
            "unsupported history schema version {}",
            file.schema_version
        );
        if file.schema_version == 2 {
            for record in &mut file.sessions {
                record.rejected_same_side_total = record.rejected_same_side_pulses.len();
            }
        }
        for (index, record) in file.sessions.iter().enumerate() {
            record.validate().with_context(|| {
                format!(
                    "invalid session {} in {}; the file was left unchanged",
                    index + 1,
                    path.display()
                )
            })?;
        }
        Ok(Self {
            sessions: file.sessions,
        })
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let file = HistoryFile {
            schema_version: 3,
            sessions: self.sessions.clone(),
        };
        atomic_write(path, serde_json::to_string_pretty(&file)?.as_bytes())
    }

    pub fn push(&mut self, record: SessionRecord) {
        self.sessions.push(record);
    }
    pub fn remove_newest_first(&mut self, index: usize) -> Option<SessionRecord> {
        let storage_index = self.sessions.len().checked_sub(index + 1)?;
        Some(self.sessions.remove(storage_index))
    }
    pub fn sessions(&self) -> &[SessionRecord] {
        &self.sessions
    }

    pub fn comparisons(&self, stream_type: StreamType, strict: bool) -> Comparisons {
        let matching: Vec<&SessionRecord> = self
            .sessions
            .iter()
            .rev()
            .filter(|record| {
                record.stream_type == stream_type && record.strict_alternation == strict
            })
            .collect();
        let previous = matching.first().copied();
        let best_bpm = matching.iter().map(|record| record.bpm).reduce(f64::max);
        let best_ur = matching
            .iter()
            .filter(|record| record.completed_taps >= 20)
            .filter_map(|record| record.interval_ur)
            .reduce(f64::min);
        let recent = matching.iter().take(10);
        let bpms: Vec<f64> = recent.clone().map(|record| record.bpm).collect();
        let urs: Vec<f64> = recent.filter_map(|record| record.interval_ur).collect();
        Comparisons {
            previous_bpm: previous.map(|record| record.bpm),
            previous_ur: previous.and_then(|record| record.interval_ur),
            best_bpm,
            best_ur,
            rolling_bpm: mean(&bpms),
            rolling_ur: mean(&urs),
        }
    }

    pub fn statistics(&self) -> Statistics {
        let bpms: Vec<f64> = self.sessions.iter().map(|record| record.bpm).collect();
        let tps: Vec<f64> = self
            .sessions
            .iter()
            .map(|record| record.taps_per_second)
            .collect();
        let urs: Vec<f64> = self
            .sessions
            .iter()
            .filter_map(|record| record.interval_ur)
            .collect();
        Statistics {
            highest_bpm: bpms.iter().copied().reduce(f64::max),
            best_ur: urs.iter().copied().reduce(f64::min),
            highest_tps: tps.iter().copied().reduce(f64::max),
            average_bpm: mean(&bpms),
            average_ur: mean(&urs),
            total_sessions: self.sessions.len(),
            total_taps: self
                .sessions
                .iter()
                .map(|record| record.completed_taps)
                .sum(),
            total_seconds: self
                .sessions
                .iter()
                .map(|record| record.duration_seconds)
                .sum(),
        }
    }
}

fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

fn validate_nonnegative(name: &str, value: f64) -> Result<()> {
    anyhow::ensure!(
        value.is_finite() && value >= 0.0,
        "{name} must be finite and nonnegative"
    );
    Ok(())
}

fn validate_pulses(name: &str, pulses: &[StoredPulse], require_zero_start: bool) -> Result<()> {
    if require_zero_start && !pulses.is_empty() {
        anyhow::ensure!(
            pulses[0].elapsed_ms == 0.0,
            "first accepted pulse must start at zero"
        );
    }
    let mut previous = 0.0;
    for pulse in pulses {
        validate_nonnegative(&format!("{name} pulse offset"), pulse.elapsed_ms)?;
        anyhow::ensure!(
            pulse.elapsed_ms >= previous,
            "{name} pulse offsets must be ordered"
        );
        previous = pulse.elapsed_ms;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::TapKey;
    use crossterm::event::KeyCode;
    use std::time::{Duration, Instant};

    #[test]
    fn schema_round_trips_and_preserves_trace_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        let mut session = Session::new(
            3,
            StreamType::Quarter,
            false,
            TapKey::Char('z'),
            TapKey::Char('x'),
        );
        let start = Instant::now();
        session.register(KeyCode::Char('z'), start);
        session.register(KeyCode::Char('x'), start + Duration::from_millis(50));
        session.register(KeyCode::Char('z'), start + Duration::from_millis(100));
        let mut history = History::default();
        history.push(SessionRecord::from_session(&session, Local::now()).unwrap());
        history.save(&path).unwrap();
        let loaded = History::load(&path).unwrap();
        assert_eq!(loaded.sessions()[0].intervals_ms, vec![50.0, 50.0]);
        assert_eq!(loaded.sessions()[0].accepted_pulses.len(), 3);
    }

    fn record_at(second: i64) -> SessionRecord {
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
        SessionRecord::from_session(
            &session,
            DateTime::from_timestamp(second, 0)
                .unwrap()
                .with_timezone(&Local),
        )
        .unwrap()
    }

    #[test]
    fn removes_records_using_newest_first_indices() {
        let mut history = History {
            sessions: vec![record_at(1), record_at(2), record_at(3)],
        };
        assert_eq!(
            history
                .remove_newest_first(0)
                .unwrap()
                .timestamp
                .timestamp(),
            3
        );
        assert_eq!(
            history
                .remove_newest_first(1)
                .unwrap()
                .timestamp
                .timestamp(),
            1
        );
        assert_eq!(history.sessions()[0].timestamp.timestamp(), 2);
    }

    #[test]
    fn malformed_history_is_rejected_without_being_changed() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("history.json");
        let mut record = record_at(1);
        record.duration_seconds = -1.0;
        let file = HistoryFile {
            schema_version: 3,
            sessions: vec![record],
        };
        let original = serde_json::to_string_pretty(&file).unwrap();
        fs::write(&path, &original).unwrap();
        assert!(History::load(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
}
