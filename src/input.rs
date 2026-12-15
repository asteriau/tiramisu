use anyhow::{bail, Result};
use crossterm::event::KeyCode;
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapKey {
    Char(char),
    Space,
    Enter,
    Tab,
    Backspace,
    Left,
    Right,
    Up,
    Down,
    Function(u8),
}

impl TapKey {
    pub fn matches(self, code: KeyCode) -> bool {
        match (self, code) {
            (Self::Char(expected), KeyCode::Char(actual)) => expected.eq_ignore_ascii_case(&actual),
            (Self::Space, KeyCode::Char(' ')) => true,
            (Self::Enter, KeyCode::Enter) => true,
            (Self::Tab, KeyCode::Tab) => true,
            (Self::Backspace, KeyCode::Backspace) => true,
            (Self::Left, KeyCode::Left) => true,
            (Self::Right, KeyCode::Right) => true,
            (Self::Up, KeyCode::Up) => true,
            (Self::Down, KeyCode::Down) => true,
            (Self::Function(expected), KeyCode::F(actual)) => expected == actual,
            _ => false,
        }
    }

    pub fn from_key_code(code: KeyCode) -> Option<Self> {
        match code {
            KeyCode::Char(' ') => Some(Self::Space),
            KeyCode::Char(value) if !value.is_control() => Some(Self::Char(value)),
            KeyCode::Enter => Some(Self::Enter),
            KeyCode::Tab => Some(Self::Tab),
            KeyCode::Backspace => Some(Self::Backspace),
            KeyCode::Left => Some(Self::Left),
            KeyCode::Right => Some(Self::Right),
            KeyCode::Up => Some(Self::Up),
            KeyCode::Down => Some(Self::Down),
            KeyCode::F(value) => Some(Self::Function(value)),
            _ => None,
        }
    }
}

impl fmt::Display for TapKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Char(value) => write!(f, "{}", value.to_ascii_lowercase()),
            Self::Space => f.write_str("space"),
            Self::Enter => f.write_str("enter"),
            Self::Tab => f.write_str("tab"),
            Self::Backspace => f.write_str("backspace"),
            Self::Left => f.write_str("left"),
            Self::Right => f.write_str("right"),
            Self::Up => f.write_str("up"),
            Self::Down => f.write_str("down"),
            Self::Function(value) => write!(f, "f{value}"),
        }
    }
}

impl FromStr for TapKey {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        let normalized = value.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "space" => Ok(Self::Space),
            "enter" => Ok(Self::Enter),
            "tab" => Ok(Self::Tab),
            "backspace" => Ok(Self::Backspace),
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            "up" => Ok(Self::Up),
            "down" => Ok(Self::Down),
            "f" => Ok(Self::Char('f')),
            value if value.starts_with('f') => {
                let number = value[1..].parse::<u8>()?;
                if (1..=24).contains(&number) {
                    Ok(Self::Function(number))
                } else {
                    bail!("function key must be between F1 and F24")
                }
            }
            value => {
                let mut characters = value.chars();
                match (characters.next(), characters.next()) {
                    (Some(character), None) if !character.is_control() => Ok(Self::Char(character)),
                    _ => bail!("unsupported tapping key: {value}"),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_through_config_format() {
        for key in [
            TapKey::Char('z'),
            TapKey::Char('f'),
            TapKey::Space,
            TapKey::Function(1),
            TapKey::Function(12),
            TapKey::Left,
        ] {
            assert_eq!(key.to_string().parse::<TapKey>().unwrap(), key);
        }
    }

    #[test]
    fn plain_f_is_a_letter_not_a_function_key() {
        assert_eq!("f".parse::<TapKey>().unwrap(), TapKey::Char('f'));
        assert_eq!("F".parse::<TapKey>().unwrap(), TapKey::Char('f'));
        assert_eq!("F5".parse::<TapKey>().unwrap(), TapKey::Function(5));
        assert!("f25".parse::<TapKey>().is_err());
    }
}
