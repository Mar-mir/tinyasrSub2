use std::io::Read;
use std::sync::atomic::AtomicBool;
use tinyasrsub::langpack::{manifest, PackStore};
use tinyasrsub::settings::{Settings, Tone, DEFAULT_COLOR};

#[test]
fn first_run_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let s = Settings::load_from(dir.path());
    assert_eq!(s.tone, Tone::Informal);
    assert_eq!(s.ctrl_mask(), 2);
    assert_eq!(s.color.as_deref(), Some(DEFAULT_COLOR));
    assert_eq!(DEFAULT_COLOR, "#FFA500");
    assert_eq!(s.source_lang, "en");
    assert!(s.ask_before_overwrite);
    assert_eq!(s.quality.beam(), 4);
}

#[test]
fn tone_mapping() {
    assert_eq!(Tone::Auto.ctrl_mask(), 0);
    assert_eq!(Tone::Informal.ctrl_mask(), 2);
    assert_eq!(Tone::Formal.ctrl_mask(), 4);
    assert_eq!(Tone::PluralYou.ctrl_mask(), 8);
}

#[test]
fn settings_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Settings::load_from(dir.path());
    s.tone = Tone::Formal;
    s.color = None;
    s.source_lang = "ja".into();
    s.save_to(dir.path()).unwrap();
    let again = Settings::load_from(dir.path());
    assert_eq!(again, s);
}

#[test]
fn broken_settings_file_gives_defaults() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("settings.json"), b"{not json").unwrap();
    assert_eq!(Settings::load_from(dir.path()), Settings::default());
}

fn store() -> (tempfile::TempDir, PackStore) {
    let d = tempfile::tempdir().unwrap();
    let s = PackStore {
        bundled_dir: d.path().join("bundled"),
        user_dir: d.path().join("user"),
    };
    std::fs::create_dir_all(&s.bundled_dir).unwrap();
    std::fs::create_dir_all(&s.user_dir).unwrap();
    for f in ["core", "en", "en_in", "fa", "fa_out"] {
        std::fs::write(s.bundled_dir.join(format!("{f}.ttpack")), b"x").unwrap();
    }
    (d, s)
}

#[test]
fn failed_download_does_not_install() {
    let (_d, s) = store();
    let cancel = AtomicBool::new(false);
    let fetch = |_u: &str| -> Result<Box<dyn Read + Send>, String> {
        Ok(Box::new(std::io::Cursor::new(vec![1u8; 10])))
    };
    let r = s.install("ja", &cancel, |_| {}, |_, _| Ok(()), &fetch);
    assert!(r.is_err());
    assert!(!s.is_installed("ja"));
    let fail = |_u: &str| -> Result<Box<dyn Read + Send>, String> { Err("offline".into()) };
    assert!(s
        .install("tr", &cancel, |_| {}, |_, _| Ok(()), &fail)
        .is_err());
    assert!(!s.is_installed("tr"));
    assert!(
        std::fs::read_dir(&s.user_dir).unwrap().next().is_none(),
        "no leftovers"
    );
}

#[test]
fn cancelled_download_does_not_install() {
    let (_d, s) = store();
    let cancel = AtomicBool::new(true);
    let fetch = |_u: &str| -> Result<Box<dyn Read + Send>, String> {
        Ok(Box::new(std::io::Cursor::new(vec![1u8; 10])))
    };
    assert!(s
        .install("ja", &cancel, |_| {}, |_, _| Ok(()), &fetch)
        .is_err());
    assert!(!s.is_installed("ja"));
}

#[test]
fn delete_removes_only_downloaded_source_packs() {
    let (_d, s) = store();
    for f in [
        "ja.ttpack",
        "ja_in.ttpack",
        "ja.installed",
        "tr.ttpack",
        "tr_in.ttpack",
        "tr.installed",
    ] {
        std::fs::write(s.user_dir.join(f), b"x").unwrap();
    }
    assert!(s.is_installed("ja") && s.is_installed("tr"));
    s.delete("ja").unwrap();
    assert!(!s.is_installed("ja"));
    assert!(s.is_installed("tr"));
    assert!(s.is_installed("en"));
    assert!(s.core().is_some() && s.target().is_some());
    assert!(s.delete("en").is_err());
    assert!(s.delete("fa").is_err());
    assert!(s.bundled_dir.join("en.ttpack").exists());
}

#[test]
fn installed_list_changes_with_install_and_delete() {
    let (_d, s) = store();
    let codes = |s: &PackStore| {
        s.installed()
            .iter()
            .map(|l| l.code.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(codes(&s), vec!["en"]);
    for f in ["tr.ttpack", "tr_in.ttpack", "tr.installed"] {
        std::fs::write(s.user_dir.join(f), b"x").unwrap();
    }
    assert_eq!(codes(&s), vec!["en", "tr"]);
    s.delete("tr").unwrap();
    assert_eq!(codes(&s), vec!["en"]);
}

#[test]
fn manifest_covers_upstream_sources() {
    let m = manifest();
    assert_eq!(m.bundled.len(), 5);
    assert!(m.languages.len() >= 80);
    let ja = m.language("ja").unwrap();
    assert!(ja.download_size() > 5_000_000 && ja.download_size() < 15_000_000);
}
