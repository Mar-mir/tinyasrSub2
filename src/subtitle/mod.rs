//! Subtitle input parsing and SRT output.

mod decode;
mod detect;
mod parsers;
pub mod srt_writer;

pub use decode::decode_bytes;
pub use detect::detect_format;

/// Decode HTML entities such as `&amp;` and `&#39;`.
pub fn html_entities(s: &str) -> String {
    parsers::decode_entities(s)
}

use std::fmt;
use std::path::Path;

/// One subtitle cue as the app uses it internally.
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    pub start_ms: i64,
    pub end_ms: i64,
    /// Cue text with markup still present where the format had it
    /// (ASS override tags, HTML like tags). Lines are separated by `\n`.
    pub text: String,
    /// Speaker or actor name when the format provides one.
    pub speaker: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Srt,
    Ass,
    Ssa,
    Vtt,
    Sbv,
    Ttml,
    Dfxp,
    Sami,
    MicroDvd,
    SubViewer,
    Mpl2,
    Lrc,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Srt => "SubRip (SRT)",
            Format::Ass => "Advanced SubStation Alpha (ASS)",
            Format::Ssa => "SubStation Alpha (SSA)",
            Format::Vtt => "WebVTT",
            Format::Sbv => "YouTube SBV",
            Format::Ttml => "TTML",
            Format::Dfxp => "DFXP",
            Format::Sami => "SAMI",
            Format::MicroDvd => "MicroDVD",
            Format::SubViewer => "SubViewer",
            Format::Mpl2 => "MPL2",
            Format::Lrc => "LRC",
        }
    }
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Non fatal notes produced while parsing.
#[derive(Debug, Clone, PartialEq)]
pub enum ParseWarning {
    /// MicroDVD file had no declared frame rate, so this rate was assumed.
    AssumedFrameRate(f64),
    /// The text encoding was guessed from a legacy code page.
    LegacyEncoding(String),
}

#[derive(Debug, Clone)]
pub struct ParsedFile {
    pub format: Format,
    pub cues: Vec<Cue>,
    pub warnings: Vec<ParseWarning>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParseError {
    Empty,
    UnsupportedFormat,
    NoCues,
    Corrupt(String),
    Io(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty file"),
            ParseError::UnsupportedFormat => write!(f, "unsupported subtitle format"),
            ParseError::NoCues => write!(f, "no cues found"),
            ParseError::Corrupt(m) => write!(f, "corrupt subtitle file: {m}"),
            ParseError::Io(m) => write!(f, "io error: {m}"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Options that affect parsing.
#[derive(Debug, Clone, Copy)]
pub struct ParseOptions {
    /// Frame rate used for MicroDVD when the file declares none.
    pub fallback_fps: f64,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            fallback_fps: 23.976,
        }
    }
}

/// Read and parse a subtitle file from disk.
pub fn parse_path(path: &Path, opts: ParseOptions) -> Result<ParsedFile, ParseError> {
    let data = std::fs::read(path).map_err(|e| ParseError::Io(e.to_string()))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    parse_bytes(&data, ext.as_deref(), opts)
}

/// Parse subtitle bytes. `ext` is the lower case file extension without a dot.
pub fn parse_bytes(
    data: &[u8],
    ext: Option<&str>,
    opts: ParseOptions,
) -> Result<ParsedFile, ParseError> {
    if data.iter().all(|b| b.is_ascii_whitespace()) {
        return Err(ParseError::Empty);
    }
    let (text, enc_warning) = decode_bytes(data);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Err(ParseError::Empty);
    }
    let format = detect_format(text, ext).ok_or(ParseError::UnsupportedFormat)?;
    if ext == Some("xml") && !matches!(format, Format::Ttml | Format::Dfxp) {
        return Err(ParseError::UnsupportedFormat);
    }
    let mut warnings = Vec::new();
    if let Some(w) = enc_warning {
        warnings.push(ParseWarning::LegacyEncoding(w));
    }
    let cues = parsers::parse(format, text, opts, &mut warnings)?;
    if cues.is_empty() {
        return Err(ParseError::NoCues);
    }
    Ok(ParsedFile {
        format,
        cues,
        warnings,
    })
}

/// Extensions the file picker offers.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "srt", "ass", "ssa", "vtt", "sbv", "ttml", "dfxp", "smi", "sami", "sub", "mpl", "mpl2", "lrc",
    "xml", "txt",
];
