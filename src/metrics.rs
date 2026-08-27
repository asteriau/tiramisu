use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StreamType {
    #[serde(rename = "1/2")]
    Half,
    #[serde(rename = "1/4")]
    Quarter,
    #[serde(rename = "1/6")]
    Sixth,
    #[serde(rename = "1/8")]
    Eighth,
}

impl StreamType {
    pub fn next(self) -> Self {
        match self {
            Self::Half => Self::Quarter,
            Self::Quarter => Self::Sixth,
            Self::Sixth => Self::Eighth,
            Self::Eighth => Self::Half,
        }
    }

    pub fn previous(self) -> Self {
        match self {
            Self::Half => Self::Eighth,
            Self::Quarter => Self::Half,
            Self::Sixth => Self::Quarter,
            Self::Eighth => Self::Sixth,
        }
    }

    fn taps_per_beat(self) -> f64 {
        match self {
            Self::Half => 2.0,
            Self::Quarter => 4.0,
            Self::Sixth => 6.0,
            Self::Eighth => 8.0,
        }
    }

    pub fn bpm(self, taps_per_second: f64) -> f64 {
        taps_per_second * 60.0 / self.taps_per_beat()
    }
}

impl fmt::Display for StreamType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = match self {
            Self::Half => "1/2",
            Self::Quarter => "1/4",
            Self::Sixth => "1/6",
            Self::Eighth => "1/8",
        };
        f.write_str(value)
    }
}

impl FromStr for StreamType {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "1/2" => Ok(Self::Half),
            "1/4" => Ok(Self::Quarter),
            "1/6" => Ok(Self::Sixth),
            "1/8" => Ok(Self::Eighth),
            _ => anyhow::bail!("stream type must be 1/2, 1/4, 1/6, or 1/8"),
        }
    }
}

pub fn taps_per_second(tap_count: usize, elapsed: Duration) -> Option<f64> {
    if tap_count < 2 || elapsed.is_zero() {
        return None;
    }
    Some((tap_count - 1) as f64 / elapsed.as_secs_f64())
}

pub fn interval_ur(intervals: &[Duration]) -> Option<f64> {
    if intervals.len() < 2 {
        return None;
    }
    let values: Vec<f64> = intervals
        .iter()
        .map(|value| value.as_secs_f64() * 1000.0)
        .collect();
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let variance = values
        .iter()
        .map(|value| {
            let difference = value - mean;
            difference * difference
        })
        .sum::<f64>()
        / values.len() as f64;
    Some(variance.sqrt() * 10.0)
}

pub fn percent_change(current: f64, baseline: f64) -> Option<f64> {
    if baseline.abs() < f64::EPSILON {
        None
    } else {
        Some((current - baseline) / baseline * 100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_tps_to_bpm_for_each_stream_type() {
        assert!((StreamType::Quarter.bpm(13.333333333) - 200.0).abs() < 0.001);
        assert_eq!(StreamType::Sixth.bpm(20.0), 200.0);
        assert!((StreamType::Eighth.bpm(26.666666667) - 200.0).abs() < 0.001);
    }

    #[test]
    fn tps_uses_intervals_between_taps() {
        assert_eq!(taps_per_second(5, Duration::from_secs(1)), Some(4.0));
        assert_eq!(taps_per_second(1, Duration::from_secs(1)), None);
    }

    #[test]
    fn interval_ur_is_zero_for_even_tapping() {
        let intervals = vec![Duration::from_millis(50); 3];
        assert_eq!(interval_ur(&intervals), Some(0.0));
    }

    #[test]
    fn interval_ur_uses_population_standard_deviation() {
        let intervals = [Duration::from_millis(40), Duration::from_millis(60)];
        assert_eq!(interval_ur(&intervals), Some(100.0));
    }
}
