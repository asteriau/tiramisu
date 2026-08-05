use crate::input::TapKey;
use crate::metrics::StreamType;
use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};

static TEMPORARY_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ConfigFile {
    left_key: String,
    right_key: String,
    default_tap_count: usize,
    default_stream_type: String,
    default_strict_alternation: bool,
    chart_glyphs: String,
}

impl Default for ConfigFile {
    fn default() -> Self {
        Self {
            left_key: "z".into(),
            right_key: "x".into(),
            default_tap_count: 100,
            default_stream_type: "1/4".into(),
            default_strict_alternation: false,
            chart_glyphs: "auto".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub left_key: TapKey,
    pub right_key: TapKey,
    pub default_tap_count: usize,
    pub default_stream_type: StreamType,
    pub default_strict_alternation: bool,
    pub chart_glyphs: GlyphMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlyphMode {
    Auto,
    Unicode,
    Ascii,
}

impl GlyphMode {
    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::Unicode,
            Self::Unicode => Self::Ascii,
            Self::Ascii => Self::Auto,
        }
    }
}

impl std::fmt::Display for GlyphMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Auto => "auto",
            Self::Unicode => "unicode",
            Self::Ascii => "ascii",
        })
    }
}

impl FromStr for GlyphMode {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "auto" => Ok(Self::Auto),
            "unicode" => Ok(Self::Unicode),
            "ascii" => Ok(Self::Ascii),
            _ => anyhow::bail!("chart_glyphs must be auto, unicode, or ascii"),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            left_key: TapKey::Char('z'),
            right_key: TapKey::Char('x'),
            default_tap_count: 100,
            default_stream_type: StreamType::Quarter,
            default_strict_alternation: false,
            chart_glyphs: GlyphMode::Auto,
        }
    }
}

impl Config {
    pub fn validate(&self) -> Result<()> {
        anyhow::ensure!(
            self.left_key != self.right_key,
            "left and right tapping keys must differ"
        );
        anyhow::ensure!(
            (2..=100_000).contains(&self.default_tap_count),
            "default tap count must be between 2 and 100000"
        );
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self> {
        let contents = fs::read_to_string(path)
            .with_context(|| format!("failed to read configuration at {}", path.display()))?;
        let file: ConfigFile = toml::from_str(&contents)
            .with_context(|| format!("invalid configuration at {}", path.display()))?;
        let config = Self {
            left_key: TapKey::from_str(&file.left_key).context("invalid left_key")?,
            right_key: TapKey::from_str(&file.right_key).context("invalid right_key")?,
            default_tap_count: file.default_tap_count,
            default_stream_type: StreamType::from_str(&file.default_stream_type)
                .context("invalid default_stream_type")?,
            default_strict_alternation: file.default_strict_alternation,
            chart_glyphs: GlyphMode::from_str(&file.chart_glyphs)
                .context("invalid chart_glyphs")?,
        };
        config.validate()?;
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        let file = ConfigFile {
            left_key: self.left_key.to_string(),
            right_key: self.right_key.to_string(),
            default_tap_count: self.default_tap_count,
            default_stream_type: self.default_stream_type.to_string(),
            default_strict_alternation: self.default_strict_alternation,
            chart_glyphs: self.chart_glyphs.to_string(),
        };
        let contents = toml::to_string_pretty(&file)?;
        atomic_write(path, contents.as_bytes())
    }
}

pub struct AppPaths {
    pub config: PathBuf,
    pub history: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Result<Self> {
        let directories = ProjectDirs::from("dev", "tiramisu", "tiramisu")
            .context("could not determine the user configuration directory")?;
        Ok(Self {
            config: directories.config_dir().join("config.toml"),
            history: directories.data_dir().join("history.json"),
        })
    }
}

pub fn atomic_write(path: &Path, contents: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .context("storage path has no parent directory")?;
    fs::create_dir_all(parent)
        .with_context(|| format!("failed to create directory {}", parent.display()))?;
    let temporary = parent.join(format!(
        ".{}.{}.{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("tiramisu"),
        std::process::id(),
        TEMPORARY_SEQUENCE.fetch_add(1, Ordering::Relaxed),
    ));
    let result = (|| -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .with_context(|| format!("failed to create temporary file {}", temporary.display()))?;
        file.write_all(contents)
            .with_context(|| format!("failed to write temporary file {}", temporary.display()))?;
        file.sync_all()
            .with_context(|| format!("failed to sync temporary file {}", temporary.display()))?;
        replace_file(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result?;
    Ok(())
}

#[cfg(not(windows))]
fn replace_file(temporary: &Path, destination: &Path) -> Result<()> {
    fs::rename(temporary, destination)
        .with_context(|| format!("failed to replace {}", destination.display()))?;
    Ok(())
}

#[cfg(windows)]
fn replace_file(temporary: &Path, destination: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let temporary_wide: Vec<u16> = temporary.as_os_str().encode_wide().chain(Some(0)).collect();
    let destination_wide: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let succeeded = unsafe {
        MoveFileExW(
            temporary_wide.as_ptr(),
            destination_wide.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if succeeded == 0 {
        return Err(std::io::Error::last_os_error())
            .with_context(|| format!("failed to replace {}", destination.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        let config = Config::default();
        config.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.left_key, config.left_key);
        assert_eq!(loaded.default_stream_type, config.default_stream_type);
    }

    #[test]
    fn rejects_duplicate_keys() {
        let config = Config {
            right_key: TapKey::Char('z'),
            ..Config::default()
        };
        assert!(config.validate().is_err());
    }

    #[test]
    fn atomic_write_replaces_an_existing_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("state");
        atomic_write(&path, b"first").unwrap();
        atomic_write(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
    }
}
