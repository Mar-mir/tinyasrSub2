//! SRT output: UTF-8 with BOM, CRLF line endings, renumbered cues and an
//! optional font color tag around every translated cue.

use super::Cue;

/// Format milliseconds as `HH:MM:SS,mmm`.
pub fn format_time(ms: i64) -> String {
    let ms = ms.max(0);
    let h = ms / 3_600_000;
    let m = (ms / 60_000) % 60;
    let s = (ms / 1000) % 60;
    let f = ms % 1000;
    format!("{h:02}:{m:02}:{s:02},{f:03}")
}

/// Build the SRT file as bytes.
///
/// `color` is a value like `#FFA500`. `None` writes plain text.
/// Empty cues stay empty and get no color tag.
pub fn write_srt(cues: &[Cue], color: Option<&str>) -> Vec<u8> {
    let mut out = String::new();
    for (i, cue) in cues.iter().enumerate() {
        out.push_str(&(i + 1).to_string());
        out.push_str("\r\n");
        out.push_str(&format_time(cue.start_ms));
        out.push_str(" --> ");
        out.push_str(&format_time(cue.end_ms));
        out.push_str("\r\n");
        let body = cue.text.trim_matches('\n').replace("\r\n", "\n");
        if !body.trim().is_empty() {
            let body = body.replace('\n', "\r\n");
            match color {
                Some(c) => {
                    out.push_str("<font color=\"");
                    out.push_str(c);
                    out.push_str("\">");
                    out.push_str(&body);
                    out.push_str("</font>");
                }
                None => out.push_str(&body),
            }
            out.push_str("\r\n");
        }
        out.push_str("\r\n");
    }
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(out.as_bytes());
    bytes
}
