//! Persistent settings stored in the per user application data folder.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DEFAULT_COLOR: &str = "#FFA500";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Auto,
    Informal,
    Formal,
    PluralYou,
}

impl Tone {
    pub const ALL: [Tone; 4] = [Tone::Informal, Tone::Formal, Tone::Auto, Tone::PluralYou];

    /// tinytranslate `ctrl_mask` value for this tone.
    pub fn ctrl_mask(self) -> u16 {
        match self {
            Tone::Auto => 0,
            Tone::Informal => 1 << 1,
            Tone::Formal => 1 << 2,
            Tone::PluralYou => 1 << 3,
        }
    }

    pub fn label_fa(self) -> &'static str {
        match self {
            Tone::Auto => "خودکار",
            Tone::Informal => "غیررسمی",
            Tone::Formal => "رسمی",
            Tone::PluralYou => "شما جمع",
        }
    }
}

impl std::fmt::Display for Tone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label_fa())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    /// Beam 4.
    Quality,
    /// Greedy decoding, beam 1.
    Fast,
}

impl Quality {
    pub fn beam(self) -> usize {
        match self {
            Quality::Quality => 4,
            Quality::Fast => 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub tone: Tone,
    pub source_lang: String,
    /// `None` means no color tag.
    pub color: Option<String>,
    /// `None` means beside the input file.
    pub output_dir: Option<PathBuf>,
    pub ask_before_overwrite: bool,
    pub quality: Quality,
    /// Frame rate for MicroDVD files without a declared rate.
    pub microdvd_fps: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tone: Tone::Informal,
            source_lang: "en".into(),
            color: Some(DEFAULT_COLOR.into()),
            output_dir: None,
            ask_before_overwrite: true,
            quality: Quality::Quality,
            microdvd_fps: 23.976,
        }
    }
}

/// Per user data folder, for example `%APPDATA%\tinyasrSub`.
pub fn data_dir() -> PathBuf {
    if let Ok(p) = std::env::var("TINYASRSUB_DATA_DIR") {
        return PathBuf::from(p);
    }
    directories::ProjectDirs::from("", "", "tinyasrSub")
        .map(|d| d.data_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("tinyasrSub"))
}

pub fn settings_path(dir: &Path) -> PathBuf {
    dir.join("settings.json")
}

impl Settings {
    /// Load settings. A missing or broken file gives the first run defaults.
    pub fn load_from(dir: &Path) -> Settings {
        std::fs::read(settings_path(dir))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join("settings.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).unwrap_or_default())?;
        std::fs::rename(tmp, settings_path(dir))
    }

    pub fn ctrl_mask(&self) -> u16 {
        self.tone.ctrl_mask()
    }
}

/// Accept `#RRGGBB` only.
pub fn valid_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}
