//! Translator loading, caching and the subtitle translation job.

use crate::langpack::PackStore;
use crate::subtitle::{self, srt_writer, Cue, Format, ParseError, ParseOptions, ParseWarning};
use crate::textprep::{self, Piece};
use crate::wrap;
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tinytranslate::{SharedCore, TranslateOptions, Translator};

pub const MAX_LINE: usize = 42;

/// Sensible thread count: physical parallelism minus one, between 1 and 8.
pub fn default_threads() -> usize {
    if let Some(n) = std::env::var("TINYASRSUB_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        return n.clamp(1, 16);
    }
    std::thread::available_parallelism()
        .map(|n| n.get().saturating_sub(1))
        .unwrap_or(2)
        .clamp(1, 8)
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineError {
    SourceMissing(String),
    ModelCorrupt(String),
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineError::SourceMissing(c) => write!(f, "source language pack missing: {c}"),
            EngineError::ModelCorrupt(m) => write!(f, "model pack corrupt: {m}"),
        }
    }
}

/// Holds the loaded model. Only one source language is kept in memory.
pub struct Engine {
    pub store: PackStore,
    pub threads: usize,
    core: Option<Arc<SharedCore>>,
    cached: Option<(String, Translator)>,
}

impl Engine {
    pub fn new(store: PackStore) -> Engine {
        Engine {
            store,
            threads: default_threads(),
            core: None,
            cached: None,
        }
    }

    pub fn loaded_language(&self) -> Option<&str> {
        self.cached.as_ref().map(|(c, _)| c.as_str())
    }

    /// Drop the cached translator, for example after a pack was deleted.
    pub fn invalidate(&mut self, code: Option<&str>) {
        match code {
            Some(c) if self.loaded_language() != Some(c) => {}
            _ => self.cached = None,
        }
    }

    /// Load or reuse a translator for `src` into Persian.
    pub fn translator(&mut self, src: &str) -> Result<&Translator, EngineError> {
        if self.loaded_language() != Some(src) {
            self.cached = None;
            let t = self.load(src)?;
            self.cached = Some((src.to_string(), t));
        }
        Ok(&self.cached.as_ref().unwrap().1)
    }

    fn load(&mut self, src: &str) -> Result<Translator, EngineError> {
        self.store
            .ensure_bundled()
            .map_err(|e| EngineError::ModelCorrupt(e.to_string()))?;
        let (se, si) = self
            .store
            .source(src)
            .ok_or_else(|| EngineError::SourceMissing(src.to_string()))?;
        let (te, to) = self
            .store
            .target()
            .ok_or_else(|| EngineError::ModelCorrupt("Persian packs are missing".into()))?;
        let res = catch_unwind(AssertUnwindSafe(|| match &self.core {
            Some(core) => Translator::load_with_core(core.clone(), &se, &si, &te, &to),
            None => {
                let core = self
                    .store
                    .core()
                    .ok_or_else(|| "core pack is missing".to_string())?;
                Translator::load_files(core, &se, &si, &te, &to)
            }
        }));
        let mut t = match res {
            Ok(Ok(t)) => t,
            Ok(Err(e)) => return Err(EngineError::ModelCorrupt(e)),
            Err(_) => return Err(EngineError::ModelCorrupt("loader panicked".into())),
        };
        t.set_threads(self.threads);
        self.core = Some(t.core.clone());
        Ok(t)
    }
}

/// Load a translator from explicit source pack paths. Used to validate downloads.
pub fn validate_source_packs(
    store: &PackStore,
    src_emb: &Path,
    src_in: &Path,
) -> Result<(), String> {
    store.ensure_bundled().map_err(|e| e.to_string())?;
    let core = store.core().ok_or("core pack is missing")?;
    let (te, to) = store.target().ok_or("Persian packs are missing")?;
    let r = catch_unwind(AssertUnwindSafe(|| {
        let t = Translator::load_files(core, src_emb, src_in, te, to)?;
        let out = t.translate_with_options(
            "1",
            TranslateOptions {
                beam: 1,
                ..Default::default()
            },
        );
        let _ = out;
        Ok::<(), String>(())
    }));
    match r {
        Ok(r) => r,
        Err(_) => Err("loader panicked".into()),
    }
}

#[derive(Debug, Clone)]
pub struct JobRequest {
    pub input: PathBuf,
    pub output: PathBuf,
    pub source_lang: String,
    pub ctrl_mask: u16,
    pub beam: usize,
    pub color: Option<String>,
    pub fallback_fps: f64,
}

#[derive(Debug, Clone)]
pub enum JobEvent {
    Parsed { format: Format, cues: usize },
    LoadingModel,
    Progress { done: usize, total: usize },
}

#[derive(Debug, Clone)]
pub struct JobReport {
    pub output: PathBuf,
    pub format: Format,
    pub cues: usize,
    /// One based cue numbers that kept their original text.
    pub failed_cues: Vec<usize>,
    pub warnings: Vec<ParseWarning>,
    pub elapsed: Duration,
}

#[derive(Debug, Clone)]
pub enum JobError {
    Parse(ParseError),
    Engine(EngineError),
    Cancelled,
    OutputNotWritable(String),
    DiskFull,
}

impl std::fmt::Display for JobError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JobError::Parse(e) => write!(f, "{e}"),
            JobError::Engine(e) => write!(f, "{e}"),
            JobError::Cancelled => write!(f, "cancelled"),
            JobError::OutputNotWritable(m) => write!(f, "output not writable: {m}"),
            JobError::DiskFull => write!(f, "not enough disk space"),
        }
    }
}

/// Parse a file for the file card on the main screen.
pub fn inspect(path: &Path, fallback_fps: f64) -> Result<subtitle::ParsedFile, ParseError> {
    subtitle::parse_path(path, ParseOptions { fallback_fps })
}

/// Translate a single cue. Returns `None` when the model failed.
pub fn translate_cue(
    tr: &Translator,
    cue_text: &str,
    format: Format,
    opt: TranslateOptions,
    memo: &mut HashMap<String, String>,
) -> Option<String> {
    let prep = textprep::prepare(cue_text, format);
    if prep.is_empty() {
        return Some(String::new());
    }
    let mut lines = Vec::new();
    for unit in &prep.units {
        let mut parts = Vec::new();
        for piece in &unit.pieces {
            match piece {
                Piece::Keep(s) => parts.push(s.clone()),
                Piece::Translate { text, tokens, html } => {
                    let key = format!("{}|{}|{}|{}", opt.ctrl_mask, opt.beam, html, text);
                    let out = if let Some(hit) = memo.get(&key) {
                        hit.clone()
                    } else {
                        let o = TranslateOptions {
                            is_html: *html,
                            ..opt
                        };
                        let raw =
                            catch_unwind(AssertUnwindSafe(|| tr.translate_with_options(text, o)))
                                .ok()?;
                        let cleaned = textprep::restore(&raw, tokens, *html, text);
                        if cleaned.trim().is_empty() {
                            return None;
                        }
                        memo.insert(key, cleaned.clone());
                        cleaned
                    };
                    parts.push(out);
                }
            }
        }
        let joined = parts.join(" ");
        if unit.dash {
            lines.push(format!("- {joined}"));
        } else {
            lines.push(joined);
        }
    }
    let lines = if lines.len() == 1 {
        wrap::wrap_two_lines(&lines[0], MAX_LINE)
    } else {
        lines
    };
    Some(lines.join("\n"))
}

/// Fallback text for a failed cue: the original with markup removed.
fn original_text(cue: &Cue, format: Format) -> String {
    textprep::clean_markup(&cue.text, format)
}

/// Run a full translation job. Output is written to a temporary file and
/// renamed only after success, so a cancelled job leaves nothing behind.
pub fn run_job(
    engine: &mut Engine,
    req: &JobRequest,
    cancel: &AtomicBool,
    mut on: impl FnMut(JobEvent),
) -> Result<JobReport, JobError> {
    let started = Instant::now();
    let parsed = inspect(&req.input, req.fallback_fps).map_err(JobError::Parse)?;
    on(JobEvent::Parsed {
        format: parsed.format,
        cues: parsed.cues.len(),
    });
    if cancel.load(Ordering::Relaxed) {
        return Err(JobError::Cancelled);
    }
    if engine.loaded_language() != Some(req.source_lang.as_str()) {
        on(JobEvent::LoadingModel);
    }
    let tr = engine
        .translator(&req.source_lang)
        .map_err(JobError::Engine)?;
    let opt = TranslateOptions {
        beam: req.beam.max(1),
        ctrl_mask: req.ctrl_mask,
        ..Default::default()
    };
    let total = parsed.cues.len();
    let mut out_cues = Vec::with_capacity(total);
    let mut failed = Vec::new();
    let mut memo = HashMap::new();
    on(JobEvent::Progress { done: 0, total });
    for (i, cue) in parsed.cues.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(JobError::Cancelled);
        }
        let text = match translate_cue(tr, &cue.text, parsed.format, opt, &mut memo) {
            Some(t) => t,
            None => {
                failed.push(i + 1);
                original_text(cue, parsed.format)
            }
        };
        out_cues.push(Cue {
            start_ms: cue.start_ms,
            end_ms: cue.end_ms,
            text,
            speaker: cue.speaker.clone(),
        });
        on(JobEvent::Progress { done: i + 1, total });
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(JobError::Cancelled);
    }
    let bytes = srt_writer::write_srt(&out_cues, req.color.as_deref());
    write_atomic(&req.output, &bytes)?;
    Ok(JobReport {
        output: req.output.clone(),
        format: parsed.format,
        cues: total,
        failed_cues: failed,
        warnings: parsed.warnings,
        elapsed: started.elapsed(),
    })
}

fn write_atomic(dest: &Path, bytes: &[u8]) -> Result<(), JobError> {
    let map = |e: std::io::Error| {
        if e.kind() == std::io::ErrorKind::StorageFull {
            JobError::DiskFull
        } else {
            JobError::OutputNotWritable(e.to_string())
        }
    };
    let dir = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(map)?;
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("output.srt");
    let tmp = dir.join(format!(".{name}.part"));
    std::fs::write(&tmp, bytes).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        map(e)
    })?;
    if dest.exists() {
        std::fs::remove_file(dest).map_err(map)?;
    }
    std::fs::rename(&tmp, dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        map(e)
    })
}
