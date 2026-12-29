//! Language pack manifest, storage, download and installation.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

pub const SOURCE_DEFAULT: &str = "en";
pub const TARGET: &str = "fa";

#[derive(Debug, Clone, Deserialize)]
pub struct PackInfo {
    pub file: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Language {
    pub code: String,
    pub name_fa: String,
    pub name_native: String,
    pub name_en: String,
    pub bundled: bool,
    pub packs: Vec<PackInfo>,
}

impl Language {
    pub fn download_size(&self) -> u64 {
        self.packs.iter().map(|p| p.size).sum()
    }
    /// Case insensitive search over every name and the code.
    pub fn matches(&self, q: &str) -> bool {
        let q = q.trim().to_lowercase();
        q.is_empty()
            || self.code.to_lowercase().contains(&q)
            || self.name_fa.contains(q.as_str())
            || self.name_native.to_lowercase().contains(&q)
            || self.name_en.to_lowercase().contains(&q)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub commit: String,
    pub base_url: String,
    pub bundled: Vec<PackInfo>,
    pub languages: Vec<Language>,
}

impl Manifest {
    pub fn language(&self, code: &str) -> Option<&Language> {
        self.languages.iter().find(|l| l.code == code)
    }
    pub fn url_for(&self, file: &str) -> String {
        format!("{}{}", self.base_url, file)
    }
}

pub const MANIFEST_JSON: &str = include_str!("../manifest/languages.json");

pub fn manifest() -> &'static Manifest {
    static M: OnceLock<Manifest> = OnceLock::new();
    M.get_or_init(|| serde_json::from_str(MANIFEST_JSON).expect("embedded manifest is valid"))
}

#[derive(Debug)]
pub enum PackError {
    UnknownLanguage,
    Cancelled,
    Download(String),
    SizeMismatch {
        file: String,
        expected: u64,
        got: u64,
    },
    HashMismatch(String),
    Corrupt(String),
    DiskFull,
    Io(String),
    Protected,
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PackError::UnknownLanguage => write!(f, "unknown language"),
            PackError::Cancelled => write!(f, "cancelled"),
            PackError::Download(m) => write!(f, "download failed: {m}"),
            PackError::SizeMismatch {
                file,
                expected,
                got,
            } => {
                write!(
                    f,
                    "size mismatch for {file}: expected {expected}, got {got}"
                )
            }
            PackError::HashMismatch(file) => write!(f, "sha256 mismatch for {file}"),
            PackError::Corrupt(m) => write!(f, "pack is corrupt: {m}"),
            PackError::DiskFull => write!(f, "not enough disk space"),
            PackError::Io(m) => write!(f, "io error: {m}"),
            PackError::Protected => write!(f, "bundled packs cannot be deleted"),
        }
    }
}

impl From<io::Error> for PackError {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::StorageFull {
            PackError::DiskFull
        } else {
            PackError::Io(e.to_string())
        }
    }
}

/// Download progress for one language.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DownloadProgress {
    pub pack_index: usize,
    pub pack_count: usize,
    pub pack_done: u64,
    pub pack_total: u64,
    pub all_done: u64,
    pub all_total: u64,
}

/// Where packs live on disk.
#[derive(Debug, Clone)]
pub struct PackStore {
    /// Read only folder with packs shipped by the installer.
    pub bundled_dir: PathBuf,
    /// Writable per user folder for extracted and downloaded packs.
    pub user_dir: PathBuf,
}

fn strip_gz(file: &str) -> &str {
    file.strip_suffix(".gz").unwrap_or(file)
}

impl PackStore {
    /// Default locations. `TINYASRSUB_MODELS_DIR` overrides the bundled folder.
    pub fn default_locations() -> PackStore {
        let bundled_dir = std::env::var("TINYASRSUB_MODELS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.join("models")))
                    .unwrap_or_else(|| PathBuf::from("models"))
            });
        let user_dir = std::env::var("TINYASRSUB_PACKS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                directories::ProjectDirs::from("", "", "tinyasrSub")
                    .map(|d| d.data_local_dir().join("packs"))
                    .unwrap_or_else(|| std::env::temp_dir().join("tinyasrSub").join("packs"))
            });
        PackStore {
            bundled_dir,
            user_dir,
        }
    }

    /// Path of an uncompressed pack such as `core.ttpack`, looking in the
    /// bundled folder first and the user folder second.
    pub fn find(&self, name: &str) -> Option<PathBuf> {
        [self.bundled_dir.join(name), self.user_dir.join(name)]
            .into_iter()
            .find(|p| p.is_file())
    }

    /// Make sure the bundled packs exist uncompressed. When the installer
    /// shipped `.ttpack.gz` files, they are extracted once into the user folder.
    pub fn ensure_bundled(&self) -> Result<(), PackError> {
        for p in &manifest().bundled {
            let name = strip_gz(&p.file);
            if self.find(name).is_some() {
                continue;
            }
            fs::create_dir_all(&self.user_dir)?;
            let tmp = self.user_dir.join(format!("{name}.part"));
            if let Some(bytes) = embedded::get(&p.file) {
                // Packs compiled into the executable.
                let digest: String = Sha256::digest(bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                if digest != p.sha256 {
                    return Err(PackError::HashMismatch(p.file.clone()));
                }
                decompress_reader(bytes, &tmp)?;
            } else {
                let gz = self.bundled_dir.join(&p.file);
                if !gz.is_file() {
                    return Err(PackError::Corrupt(format!("{name} is missing")));
                }
                decompress(&gz, &tmp)?;
            }
            fs::rename(&tmp, self.user_dir.join(name))?;
        }
        Ok(())
    }

    pub fn core(&self) -> Option<PathBuf> {
        self.find("core.ttpack")
    }

    pub fn target(&self) -> Option<(PathBuf, PathBuf)> {
        Some((
            self.find(&format!("{TARGET}.ttpack"))?,
            self.find(&format!("{TARGET}_out.ttpack"))?,
        ))
    }

    pub fn source(&self, code: &str) -> Option<(PathBuf, PathBuf)> {
        let lang = manifest().language(code)?;
        if !lang.bundled && !self.user_dir.join(marker(code)).is_file() {
            return None;
        }
        Some((
            self.find(&format!("{code}.ttpack"))?,
            self.find(&format!("{code}_in.ttpack"))?,
        ))
    }

    pub fn is_installed(&self, code: &str) -> bool {
        self.source(code).is_some()
    }

    /// Installed source languages in manifest order, bundled first.
    pub fn installed(&self) -> Vec<&'static Language> {
        let mut v: Vec<&Language> = manifest()
            .languages
            .iter()
            .filter(|l| self.is_installed(&l.code))
            .collect();
        v.sort_by_key(|l| !l.bundled);
        v
    }

    /// Remove a downloaded source language. Bundled packs are refused.
    pub fn delete(&self, code: &str) -> Result<(), PackError> {
        let lang = manifest()
            .language(code)
            .ok_or(PackError::UnknownLanguage)?;
        if lang.bundled || code == TARGET {
            return Err(PackError::Protected);
        }
        let _ = fs::remove_file(self.user_dir.join(marker(code)));
        for p in &lang.packs {
            let f = self.user_dir.join(strip_gz(&p.file));
            if f.exists() {
                fs::remove_file(f)?;
            }
        }
        Ok(())
    }

    /// Download, verify, decompress, validate and install one source language.
    ///
    /// `validate` receives the paths of the two decompressed packs before
    /// they are moved into place. It should try to load a translator.
    pub fn install(
        &self,
        code: &str,
        cancel: &AtomicBool,
        mut progress: impl FnMut(DownloadProgress),
        validate: impl FnOnce(&Path, &Path) -> Result<(), String>,
        fetch: &dyn Fn(&str) -> Result<Box<dyn Read + Send>, String>,
    ) -> Result<(), PackError> {
        let m = manifest();
        let lang = m.language(code).ok_or(PackError::UnknownLanguage)?;
        let tmp_dir = self.user_dir.join(format!(".download-{code}"));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir)?;
        let result = (|| {
            let all_total = lang.download_size();
            let mut all_done = 0u64;
            let mut extracted = Vec::new();
            for (i, pack) in lang.packs.iter().enumerate() {
                let gz = tmp_dir.join(&pack.file);
                let reader = fetch(&m.url_for(&pack.file)).map_err(PackError::Download)?;
                let base = all_done;
                let got = copy_with_progress(reader, &gz, cancel, |n| {
                    progress(DownloadProgress {
                        pack_index: i,
                        pack_count: lang.packs.len(),
                        pack_done: n,
                        pack_total: pack.size,
                        all_done: base + n,
                        all_total,
                    })
                })?;
                if got != pack.size {
                    return Err(PackError::SizeMismatch {
                        file: pack.file.clone(),
                        expected: pack.size,
                        got,
                    });
                }
                if sha256_file(&gz)? != pack.sha256 {
                    return Err(PackError::HashMismatch(pack.file.clone()));
                }
                all_done += got;
                if cancel.load(Ordering::Relaxed) {
                    return Err(PackError::Cancelled);
                }
                let out = tmp_dir.join(strip_gz(&pack.file));
                decompress(&gz, &out)?;
                let _ = fs::remove_file(&gz);
                extracted.push(out);
            }
            if cancel.load(Ordering::Relaxed) {
                return Err(PackError::Cancelled);
            }
            validate(&extracted[0], &extracted[1]).map_err(PackError::Corrupt)?;
            // Move into place, then write the marker. Without the marker the
            // language does not count as installed.
            for f in &extracted {
                let dest = self.user_dir.join(f.file_name().unwrap());
                let _ = fs::remove_file(&dest);
                fs::rename(f, dest)?;
            }
            fs::write(self.user_dir.join(marker(code)), m.commit.as_bytes())?;
            Ok(())
        })();
        let _ = fs::remove_dir_all(&tmp_dir);
        result
    }
}

/// English to Persian packs compiled into the executable.
///
/// Build with `--features embed-models` and set `TINYASRSUB_EMBED_DIR` to a
/// folder holding the five verified `.ttpack.gz` files.
pub mod embedded {
    #[cfg(feature = "embed-models")]
    pub fn get(name: &str) -> Option<&'static [u8]> {
        macro_rules! pack {
            ($f:literal) => {
                include_bytes!(concat!(env!("TINYASRSUB_EMBED_DIR"), "/", $f)) as &'static [u8]
            };
        }
        Some(match name {
            "core.ttpack.gz" => pack!("core.ttpack.gz"),
            "en.ttpack.gz" => pack!("en.ttpack.gz"),
            "en_in.ttpack.gz" => pack!("en_in.ttpack.gz"),
            "fa.ttpack.gz" => pack!("fa.ttpack.gz"),
            "fa_out.ttpack.gz" => pack!("fa_out.ttpack.gz"),
            _ => return None,
        })
    }

    #[cfg(not(feature = "embed-models"))]
    pub fn get(_name: &str) -> Option<&'static [u8]> {
        None
    }

    /// True when this build carries the default packs inside the executable.
    pub const PRESENT: bool = cfg!(feature = "embed-models");
}

fn marker(code: &str) -> String {
    format!("{code}.installed")
}

/// Default fetcher. `TINYASRSUB_PACK_SOURCE` may point to a local folder
/// with the upstream `models` files, which is used for offline tests.
pub fn http_fetch(url: &str) -> Result<Box<dyn Read + Send>, String> {
    if let Ok(dir) = std::env::var("TINYASRSUB_PACK_SOURCE") {
        let name = url.rsplit('/').next().unwrap_or_default();
        let f = File::open(Path::new(&dir).join(name)).map_err(|e| e.to_string())?;
        return Ok(Box::new(BufReader::new(f)));
    }
    let builder = ureq::Agent::config_builder();
    #[cfg(windows)]
    let builder = builder.tls_config(
        ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build(),
    );
    let agent: ureq::Agent = builder
        .timeout_connect(Some(std::time::Duration::from_secs(20)))
        .user_agent(concat!("tinyasrSub/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let resp = agent.get(url).call().map_err(|e| e.to_string())?;
    Ok(Box::new(resp.into_body().into_reader()))
}

fn copy_with_progress(
    mut reader: Box<dyn Read + Send>,
    dest: &Path,
    cancel: &AtomicBool,
    mut on: impl FnMut(u64),
) -> Result<u64, PackError> {
    let mut w = BufWriter::new(File::create(dest)?);
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    let mut last_report = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(PackError::Cancelled);
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(PackError::Download(e.to_string())),
        };
        w.write_all(&buf[..n])?;
        total += n as u64;
        if total - last_report >= 256 * 1024 {
            last_report = total;
            on(total);
        }
    }
    w.flush()?;
    on(total);
    Ok(total)
}

pub fn sha256_file(p: &Path) -> Result<String, PackError> {
    let mut r = BufReader::new(File::open(p)?);
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Decompress a `.gz` file.
pub fn decompress(src: &Path, dest: &Path) -> Result<(), PackError> {
    decompress_reader(BufReader::new(File::open(src)?), dest)
}

/// Decompress gzip data from any reader into `dest`.
pub fn decompress_reader(r: impl Read, dest: &Path) -> Result<(), PackError> {
    let mut d = flate2::read::GzDecoder::new(r);
    let mut w = BufWriter::new(File::create(dest)?);
    io::copy(&mut d, &mut w).map_err(|e| {
        if e.kind() == io::ErrorKind::StorageFull {
            PackError::DiskFull
        } else {
            PackError::Corrupt(e.to_string())
        }
    })?;
    w.flush()?;
    Ok(())
}

/// Human readable size in MiB, Persian digits are left to the UI.
pub fn mib(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1024.0 / 1024.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_entries_have_both_packs() {
        for l in &manifest().languages {
            assert_eq!(l.packs.len(), 2, "{}", l.code);
            assert_eq!(l.packs[0].file, format!("{}.ttpack.gz", l.code));
            assert_eq!(l.packs[1].file, format!("{}_in.ttpack.gz", l.code));
            assert!(l.packs.iter().all(|p| p.size > 0 && p.sha256.len() == 64));
            assert!(!l.name_fa.is_empty() && !l.name_en.is_empty() && !l.name_native.is_empty());
        }
    }

    #[test]
    fn japanese_and_turkish_exist() {
        assert!(manifest().language("ja").is_some());
        assert!(manifest().language("tr").is_some());
        assert!(manifest().language("fa").is_none());
    }

    #[test]
    fn download_url_uses_pinned_commit() {
        let m = manifest();
        assert_eq!(m.commit, crate::TINYTRANSLATE_COMMIT);
        let u = m.url_for("ja.ttpack.gz");
        assert_eq!(
            u,
            "https://raw.githubusercontent.com/dkaraush/tinytranslate/7a5531ca12c0712394664dd7dc9f94d888c9a6c5/models/ja.ttpack.gz"
        );
        assert!(!u.contains("/main/") && !u.contains("/master/"));
    }

    #[test]
    fn search_by_all_names() {
        let ja = manifest().language("ja").unwrap();
        assert!(ja.matches("ژاپنی"));
        assert!(ja.matches("日本"));
        assert!(ja.matches("japan"));
        assert!(ja.matches("JA"));
        assert!(!ja.matches("ترکی"));
    }
}
