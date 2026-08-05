use crate::input::TapKey;
use crate::metrics::{interval_ur, taps_per_second, StreamType};
use crossterm::event::KeyCode;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

pub const ROLLING_INTERVALS: usize = 32;
const MAX_RETAINED_REJECTIONS: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TapSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterResult {
    Ignored,
    Accepted(TapSide),
    Rejected(TapSide),
}

#[derive(Debug, Clone, Copy)]
pub struct TapEvent {
    pub side: TapSide,
    pub at: Instant,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub target_taps: usize,
    pub stream_type: StreamType,
    pub strict_alternation: bool,
    left_key: TapKey,
    right_key: TapKey,
    taps: Vec<Instant>,
    sides: Vec<TapSide>,
    accepted: Vec<TapEvent>,
    intervals: Vec<Duration>,
    rejected: Vec<TapEvent>,
    rejected_total: usize,
    last_accepted: Option<TapEvent>,
}

impl Session {
    pub fn new(
        target_taps: usize,
        stream_type: StreamType,
        strict_alternation: bool,
        left_key: TapKey,
        right_key: TapKey,
    ) -> Self {
        Self {
            target_taps,
            stream_type,
            strict_alternation,
            left_key,
            right_key,
            taps: Vec::with_capacity(target_taps),
            sides: Vec::with_capacity(target_taps),
            accepted: Vec::with_capacity(target_taps),
            intervals: Vec::with_capacity(target_taps.saturating_sub(1)),
            rejected: Vec::new(),
            rejected_total: 0,
            last_accepted: None,
        }
    }

    pub fn register(&mut self, code: KeyCode, timestamp: Instant) -> RegisterResult {
        if self.is_complete() {
            return RegisterResult::Ignored;
        }
        let side = if self.left_key.matches(code) {
            TapSide::Left
        } else if self.right_key.matches(code) {
            TapSide::Right
        } else {
            return RegisterResult::Ignored;
        };
        if self.strict_alternation && self.sides.last() == Some(&side) {
            self.rejected_total += 1;
            if self.rejected.len() < MAX_RETAINED_REJECTIONS {
                self.rejected.push(TapEvent {
                    side,
                    at: timestamp,
                });
            }
            return RegisterResult::Rejected(side);
        }
        if let Some(previous) = self.taps.last() {
            self.intervals
                .push(timestamp.saturating_duration_since(*previous));
        }
        self.taps.push(timestamp);
        self.sides.push(side);
        let event = TapEvent {
            side,
            at: timestamp,
        };
        self.accepted.push(event);
        self.last_accepted = Some(event);
        RegisterResult::Accepted(side)
    }

    pub fn tap_count(&self) -> usize {
        self.taps.len()
    }
    pub fn remaining(&self) -> usize {
        self.target_taps.saturating_sub(self.tap_count())
    }
    pub fn is_complete(&self) -> bool {
        self.tap_count() >= self.target_taps
    }
    pub fn has_started(&self) -> bool {
        !self.taps.is_empty()
    }
    pub fn accepted_events(&self) -> &[TapEvent] {
        &self.accepted
    }
    pub fn rejected_events(&self) -> &[TapEvent] {
        &self.rejected
    }
    pub fn intervals_ms(&self) -> Vec<f64> {
        self.intervals
            .iter()
            .map(|v| v.as_secs_f64() * 1000.0)
            .collect()
    }
    pub fn rejected_count(&self) -> usize {
        self.rejected_total
    }
    pub fn last_accepted(&self) -> Option<TapEvent> {
        self.last_accepted
    }
    pub fn last_rejected(&self) -> Option<TapEvent> {
        self.rejected.last().copied()
    }
    pub fn side_count(&self, side: TapSide) -> usize {
        self.sides.iter().filter(|value| **value == side).count()
    }

    pub fn elapsed(&self, now: Instant) -> Duration {
        match (self.taps.first(), self.taps.last()) {
            (Some(first), Some(last)) if self.is_complete() => last.duration_since(*first),
            (Some(first), _) => now.saturating_duration_since(*first),
            _ => Duration::ZERO,
        }
    }

    pub fn measured_elapsed(&self) -> Duration {
        match (self.taps.first(), self.taps.last()) {
            (Some(first), Some(last)) => last.duration_since(*first),
            _ => Duration::ZERO,
        }
    }

    pub fn taps_per_second(&self) -> Option<f64> {
        taps_per_second(self.tap_count(), self.measured_elapsed())
    }
    pub fn bpm(&self) -> Option<f64> {
        self.taps_per_second()
            .map(|value| self.stream_type.bpm(value))
    }
    pub fn interval_ur(&self) -> Option<f64> {
        interval_ur(&self.intervals)
    }

    pub fn rolling_bpm(&self) -> Vec<f64> {
        let intervals = self.intervals_ms();
        (0..intervals.len())
            .map(|index| {
                let start = (index + 1).saturating_sub(ROLLING_INTERVALS);
                let window = &intervals[start..=index];
                let tps = window.len() as f64 * 1000.0 / window.iter().sum::<f64>();
                self.stream_type.bpm(tps)
            })
            .filter(|value| value.is_finite())
            .collect()
    }

    pub fn deviations_ms(&self) -> Vec<f64> {
        let intervals = self.intervals_ms();
        (0..intervals.len())
            .map(|index| {
                let start = (index + 1).saturating_sub(ROLLING_INTERVALS);
                let window = &intervals[start..=index];
                intervals[index] - window.iter().sum::<f64>() / window.len() as f64
            })
            .collect()
    }

    pub fn expected_key(&self) -> Option<TapKey> {
        if !self.strict_alternation {
            return None;
        }
        match self.sides.last() {
            None => None,
            Some(TapSide::Left) => Some(self.right_key),
            Some(TapSide::Right) => Some(self.left_key),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(strict: bool) -> Session {
        Session::new(
            3,
            StreamType::Quarter,
            strict,
            TapKey::Char('z'),
            TapKey::Char('x'),
        )
    }

    #[test]
    fn free_mode_tracks_repeated_sides_and_intervals() {
        let mut value = session(false);
        let start = Instant::now();
        assert_eq!(
            value.register(KeyCode::Char('z'), start),
            RegisterResult::Accepted(TapSide::Left)
        );
        assert_eq!(
            value.register(KeyCode::Char('z'), start + Duration::from_millis(50)),
            RegisterResult::Accepted(TapSide::Left)
        );
        assert_eq!(
            value
                .accepted_events()
                .iter()
                .map(|event| event.side)
                .collect::<Vec<_>>(),
            vec![TapSide::Left, TapSide::Left]
        );
        assert_eq!(value.intervals_ms(), vec![50.0]);
    }

    #[test]
    fn strict_mode_tracks_rejections_without_affecting_intervals() {
        let mut value = session(true);
        let start = Instant::now();
        value.register(KeyCode::Char('z'), start);
        assert_eq!(
            value.register(KeyCode::Char('z'), start + Duration::from_millis(10)),
            RegisterResult::Rejected(TapSide::Left)
        );
        value.register(KeyCode::Char('x'), start + Duration::from_millis(50));
        assert_eq!(value.rejected_count(), 1);
        assert_eq!(value.intervals_ms(), vec![50.0]);
    }

    #[test]
    fn rolling_bpm_uses_interval_window() {
        let mut value = session(false);
        let start = Instant::now();
        value.register(KeyCode::Char('z'), start);
        value.register(KeyCode::Char('x'), start + Duration::from_millis(50));
        value.register(KeyCode::Char('z'), start + Duration::from_millis(100));
        assert_eq!(value.rolling_bpm(), vec![300.0, 300.0]);
        assert_eq!(value.deviations_ms(), vec![0.0, 0.0]);
    }

    #[test]
    fn rejected_trace_is_bounded_but_total_remains_exact() {
        let mut value = session(true);
        let start = Instant::now();
        value.register(KeyCode::Char('z'), start);
        for offset in 1..=MAX_RETAINED_REJECTIONS + 50 {
            value.register(
                KeyCode::Char('z'),
                start + Duration::from_millis(offset as u64),
            );
        }
        assert_eq!(value.rejected_events().len(), MAX_RETAINED_REJECTIONS);
        assert_eq!(value.rejected_count(), MAX_RETAINED_REJECTIONS + 50);
    }
}
