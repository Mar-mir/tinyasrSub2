//! Format detection. Content first, extension second.

use super::Format;
use regex::Regex;
use std::sync::OnceLock;

struct Patterns {
    srt: Regex,
    sbv: Regex,
    subviewer: Regex,
    microdvd: Regex,
    mpl2: Regex,
    lrc: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        srt: Regex::new(
            r"^\s*\d{1,3}:\d{1,2}:\d{1,2}[,.]\d{1,3}\s*-->\s*\d{1,3}:\d{1,2}:\d{1,2}[,.]\d{1,3}",
        )
        .unwrap(),
        sbv: Regex::new(r"^\s*\d{1,2}:\d{2}:\d{2}\.\d{3}\s*,\s*\d{1,2}:\d{2}:\d{2}\.\d{3}\s*$")
            .unwrap(),
        subviewer: Regex::new(r"^\s*\d{2}:\d{2}:\d{2}\.\d{2}\s*,\s*\d{2}:\d{2}:\d{2}\.\d{2}\s*$")
            .unwrap(),
        microdvd: Regex::new(r"^\s*\{\d+\}\{\d*\}").unwrap(),
        mpl2: Regex::new(r"^\s*\[\d+\]\[\d*\]").unwrap(),
        lrc: Regex::new(r"^\s*\[\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?\]").unwrap(),
    })
}

/// Detect the subtitle format of decoded text.
pub fn detect_format(text: &str, ext: Option<&str>) -> Option<Format> {
    let head: String = text.chars().take(4000).collect();
    let trimmed = head.trim_start();
    let lower = head.to_ascii_lowercase();

    if trimmed.starts_with("WEBVTT") {
        return Some(Format::Vtt);
    }
    if lower.contains("[script info]")
        || (lower.contains("[events]") && lower.contains("dialogue:"))
    {
        let is_ssa = lower.contains("[v4 styles]")
            || (lower.contains("scripttype: v4.00") && !lower.contains("scripttype: v4.00+"));
        let is_ass = lower.contains("[v4+ styles]") || lower.contains("scripttype: v4.00+");
        return Some(if is_ass {
            Format::Ass
        } else if is_ssa {
            Format::Ssa
        } else if ext == Some("ssa") {
            Format::Ssa
        } else {
            Format::Ass
        });
    }
    if lower.contains("<sami") {
        return Some(Format::Sami);
    }
    if lower.contains("<tt ") || lower.contains("<tt>") || lower.contains("<tt:tt") {
        let is_dfxp = lower.contains("ttaf1") || ext == Some("dfxp");
        return Some(if is_dfxp { Format::Dfxp } else { Format::Ttml });
    }

    let p = patterns();
    let mut counts = [0usize; 6]; // srt sbv subviewer microdvd mpl2 lrc
    let mut sv_header = false;
    for line in text.lines().take(400) {
        let l = line.trim_start_matches('\u{feff}');
        if l.trim().eq_ignore_ascii_case("[information]")
            || l.trim().eq_ignore_ascii_case("[subtitle]")
        {
            sv_header = true;
        }
        if p.srt.is_match(l) {
            counts[0] += 1;
        } else if p.sbv.is_match(l) {
            counts[1] += 1;
        } else if p.subviewer.is_match(l) {
            counts[2] += 1;
        } else if p.microdvd.is_match(l) {
            counts[3] += 1;
        } else if p.mpl2.is_match(l) {
            counts[4] += 1;
        } else if p.lrc.is_match(l) {
            counts[5] += 1;
        }
    }
    if sv_header && counts[2] > 0 {
        return Some(Format::SubViewer);
    }
    let (best, n) = counts
        .iter()
        .enumerate()
        .max_by_key(|(_, c)| **c)
        .map(|(i, c)| (i, *c))?;
    if n == 0 {
        return None;
    }
    // Break ties using the extension.
    let by_ext = match ext {
        Some("srt") => Some(0),
        Some("sbv") => Some(1),
        Some("mpl") | Some("mpl2") => Some(4),
        Some("lrc") => Some(5),
        _ => None,
    };
    let idx = match by_ext {
        Some(e) if counts[e] == n => e,
        _ => best,
    };
    Some(match idx {
        0 => Format::Srt,
        1 => Format::Sbv,
        2 => Format::SubViewer,
        3 => Format::MicroDvd,
        4 => Format::Mpl2,
        _ => Format::Lrc,
    })
}
