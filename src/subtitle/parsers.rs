//! Focused parsers for every supported input format.
//!
//! The parsers are tolerant. They skip blocks they cannot read instead of
//! failing the whole file, and they never panic on malformed input.

use super::{Cue, Format, ParseError, ParseOptions, ParseWarning};
use regex::Regex;
use std::sync::OnceLock;

pub fn parse(
    format: Format,
    text: &str,
    opts: ParseOptions,
    warnings: &mut Vec<ParseWarning>,
) -> Result<Vec<Cue>, ParseError> {
    let cues = match format {
        Format::Srt => parse_srt(text),
        Format::Vtt => parse_vtt(text),
        Format::Ass | Format::Ssa => parse_ass(text),
        Format::Sbv => parse_sbv(text),
        Format::Ttml | Format::Dfxp => parse_ttml(text)?,
        Format::Sami => parse_sami(text),
        Format::MicroDvd => parse_microdvd(text, opts, warnings),
        Format::SubViewer => parse_subviewer(text),
        Format::Mpl2 => parse_mpl2(text),
        Format::Lrc => parse_lrc(text),
    };
    Ok(cues
        .into_iter()
        .filter(|c| c.end_ms >= c.start_ms && c.start_ms >= 0)
        .collect())
}

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}

/// Parse `h:mm:ss[,.]fff` or `mm:ss.fff` into milliseconds.
/// `frac_digits_scale` handles centiseconds and plain fractions.
pub(crate) fn parse_clock(s: &str) -> Option<i64> {
    let s = s.trim();
    let (main, frac) = match s.find([',', '.']) {
        Some(i) => (&s[..i], &s[i + 1..]),
        None => (s, ""),
    };
    let parts: Vec<&str> = main.split(':').collect();
    let nums: Option<Vec<i64>> = parts.iter().map(|p| p.trim().parse::<i64>().ok()).collect();
    let nums = nums?;
    let (h, m, sec) = match nums.as_slice() {
        [h, m, s] => (*h, *m, *s),
        [m, s] => (0, *m, *s),
        [s] => (0, 0, *s),
        _ => return None,
    };
    let frac_ms = if frac.is_empty() {
        0
    } else {
        let digits: String = frac.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            0
        } else {
            let v: i64 = digits.parse().ok()?;
            match digits.len() {
                1 => v * 100,
                2 => v * 10,
                3 => v,
                n => v / 10i64.pow((n - 3) as u32),
            }
        }
    };
    Some(((h * 60 + m) * 60 + sec) * 1000 + frac_ms)
}

// ---------------------------------------------------------------- SRT

fn parse_srt(text: &str) -> Vec<Cue> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = re(
        &R,
        r"^\s*(\d{1,3}:\d{1,2}:\d{1,2}[,.]\d{1,3})\s*-->\s*(\d{1,3}:\d{1,2}:\d{1,2}[,.]\d{1,3})",
    );
    let lines: Vec<&str> = text.lines().collect();
    let mut cues = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if let Some(c) = r.captures(lines[i]) {
            let start = parse_clock(&c[1]);
            let end = parse_clock(&c[2]);
            i += 1;
            let mut body: Vec<&str> = Vec::new();
            while i < lines.len() {
                let l = lines[i];
                if l.trim().is_empty() {
                    // A blank line ends the cue unless the next lines are not a new cue
                    // and not an index followed by a timing line.
                    break;
                }
                // Guard against missing blank lines: an index line followed by timing.
                if r.is_match(l) {
                    break;
                }
                if l.trim().chars().all(|ch| ch.is_ascii_digit())
                    && i + 1 < lines.len()
                    && r.is_match(lines[i + 1])
                {
                    break;
                }
                body.push(l);
                i += 1;
            }
            if let (Some(s), Some(e)) = (start, end) {
                cues.push(Cue {
                    start_ms: s,
                    end_ms: e,
                    text: body.join("\n"),
                    speaker: None,
                });
            }
        } else {
            i += 1;
        }
    }
    cues
}

// ---------------------------------------------------------------- WebVTT

fn parse_vtt(text: &str) -> Vec<Cue> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = re(
        &R,
        r"^\s*((?:\d+:)?\d{1,2}:\d{2}\.\d{1,3})\s*-->\s*((?:\d+:)?\d{1,2}:\d{2}\.\d{1,3})(.*)$",
    );
    static V: OnceLock<Regex> = OnceLock::new();
    let voice = re(&V, r"<v(?:\.[^\s>]*)?\s+([^>]+)>");
    let lines: Vec<&str> = text.lines().collect();
    let mut cues = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i].trim();
        if l.starts_with("NOTE") || l.starts_with("STYLE") || l.starts_with("REGION") {
            // Skip the whole block.
            while i < lines.len() && !lines[i].trim().is_empty() {
                i += 1;
            }
            continue;
        }
        if let Some(c) = r.captures(lines[i]) {
            let s = parse_clock(&c[1]);
            let e = parse_clock(&c[2]);
            i += 1;
            let mut body = Vec::new();
            while i < lines.len() && !lines[i].trim().is_empty() {
                body.push(lines[i]);
                i += 1;
            }
            let joined = body.join("\n");
            let speaker = voice.captures(&joined).map(|c| c[1].trim().to_string());
            if let (Some(s), Some(e)) = (s, e) {
                cues.push(Cue {
                    start_ms: s,
                    end_ms: e,
                    text: joined,
                    speaker,
                });
            }
        } else {
            i += 1;
        }
    }
    cues
}

// ---------------------------------------------------------------- ASS / SSA

fn parse_ass(text: &str) -> Vec<Cue> {
    let mut in_events = false;
    let mut fields: Vec<String> = Vec::new();
    let mut cues = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_events = line.eq_ignore_ascii_case("[events]");
            continue;
        }
        if !in_events {
            continue;
        }
        if let Some(rest) = strip_prefix_ci(line, "format:") {
            fields = rest
                .split(',')
                .map(|f| f.trim().to_ascii_lowercase())
                .collect();
            continue;
        }
        let Some(rest) = strip_prefix_ci(line, "dialogue:") else {
            continue;
        };
        if fields.is_empty() {
            fields = [
                "layer", "start", "end", "style", "name", "marginl", "marginr", "marginv",
                "effect", "text",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
        }
        let n = fields.len();
        let parts: Vec<&str> = rest.splitn(n, ',').collect();
        if parts.len() < n {
            continue;
        }
        let get = |name: &str| {
            fields
                .iter()
                .position(|f| f == name)
                .map(|i| parts[i].trim())
        };
        let (Some(s), Some(e)) = (
            get("start").and_then(parse_clock),
            get("end").and_then(parse_clock),
        ) else {
            continue;
        };
        let text_idx = fields.iter().position(|f| f == "text").unwrap_or(n - 1);
        let body = parts[text_idx]
            .replace("\\N", "\n")
            .replace("\\n", "\n")
            .replace("\\h", " ");
        let speaker = get("name").filter(|s| !s.is_empty()).map(|s| s.to_string());
        cues.push(Cue {
            start_ms: s,
            end_ms: e,
            text: body,
            speaker,
        });
    }
    // ASS events are not always sorted. Keep file order but sort by start for stable output.
    cues.sort_by_key(|c| c.start_ms);
    cues
}

fn strip_prefix_ci<'a>(s: &'a str, p: &str) -> Option<&'a str> {
    if s.len() >= p.len() && s.is_char_boundary(p.len()) && s[..p.len()].eq_ignore_ascii_case(p) {
        Some(&s[p.len()..])
    } else {
        None
    }
}

// ---------------------------------------------------------------- SBV

fn parse_sbv(text: &str) -> Vec<Cue> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = re(
        &R,
        r"^\s*(\d{1,2}:\d{2}:\d{2}\.\d{1,3})\s*,\s*(\d{1,2}:\d{2}:\d{2}\.\d{1,3})\s*$",
    );
    block_parse(text, r, |b| b.join("\n"))
}

fn block_parse(text: &str, r: &Regex, body_fn: impl Fn(&[&str]) -> String) -> Vec<Cue> {
    let lines: Vec<&str> = text.lines().collect();
    let mut cues = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if let Some(c) = r.captures(lines[i]) {
            let s = parse_clock(&c[1]);
            let e = parse_clock(&c[2]);
            i += 1;
            let mut body = Vec::new();
            while i < lines.len() && !lines[i].trim().is_empty() && !r.is_match(lines[i]) {
                body.push(lines[i]);
                i += 1;
            }
            if let (Some(s), Some(e)) = (s, e) {
                cues.push(Cue {
                    start_ms: s,
                    end_ms: e,
                    text: body_fn(&body),
                    speaker: None,
                });
            }
        } else {
            i += 1;
        }
    }
    cues
}

// ---------------------------------------------------------------- SubViewer

fn parse_subviewer(text: &str) -> Vec<Cue> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = re(
        &R,
        r"^\s*(\d{2}:\d{2}:\d{2}\.\d{2})\s*,\s*(\d{2}:\d{2}:\d{2}\.\d{2})\s*$",
    );
    block_parse(text, r, |b| {
        b.join("\n").replace("[br]", "\n").replace("[BR]", "\n")
    })
}

// ---------------------------------------------------------------- MicroDVD

fn parse_microdvd(text: &str, opts: ParseOptions, warnings: &mut Vec<ParseWarning>) -> Vec<Cue> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = re(&R, r"^\s*\{(\d+)\}\{(\d*)\}(.*)$");
    let mut fps: Option<f64> = None;
    let mut raw: Vec<(i64, Option<i64>, String)> = Vec::new();
    for line in text.lines() {
        let Some(c) = r.captures(line) else { continue };
        let a: i64 = c[1].parse().unwrap_or(0);
        let b: Option<i64> = c[2].parse().ok();
        let body = c[3].to_string();
        // A first line like {1}{1}23.976 declares the frame rate.
        if raw.is_empty() && fps.is_none() && a <= 1 && b.unwrap_or(0) <= 1 {
            if let Ok(v) = body.trim().replace(',', ".").parse::<f64>() {
                if v > 1.0 && v < 200.0 {
                    fps = Some(v);
                    continue;
                }
            }
        }
        raw.push((a, b, body));
    }
    let fps = match fps {
        Some(f) => f,
        None => {
            warnings.push(ParseWarning::AssumedFrameRate(opts.fallback_fps));
            opts.fallback_fps
        }
    };
    let to_ms = |f: i64| ((f as f64) * 1000.0 / fps).round() as i64;
    let mut cues = Vec::new();
    for idx in 0..raw.len() {
        let (a, b, ref body) = raw[idx];
        let end_frame = match b {
            Some(b) => b,
            None => raw
                .get(idx + 1)
                .map(|n| n.0)
                .unwrap_or(a + (fps * 3.0) as i64),
        };
        let text = strip_microdvd_codes(body).replace('|', "\n");
        cues.push(Cue {
            start_ms: to_ms(a),
            end_ms: to_ms(end_frame),
            text,
            speaker: None,
        });
    }
    cues
}

fn strip_microdvd_codes(s: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = re(&R, r"\{[yYcCfFsSPpoO]:[^}]*\}");
    r.replace_all(s, "").into_owned()
}

// ---------------------------------------------------------------- MPL2

fn parse_mpl2(text: &str) -> Vec<Cue> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = re(&R, r"^\s*\[(\d+)\]\[(\d*)\](.*)$");
    let mut raw = Vec::new();
    for line in text.lines() {
        if let Some(c) = r.captures(line) {
            let a: i64 = c[1].parse().unwrap_or(0);
            let b: Option<i64> = c[2].parse().ok();
            raw.push((a, b, c[3].to_string()));
        }
    }
    let mut cues = Vec::new();
    for idx in 0..raw.len() {
        let (a, b, ref body) = raw[idx];
        let end = b.unwrap_or_else(|| raw.get(idx + 1).map(|n| n.0).unwrap_or(a + 30));
        // MPL2 lines may start with '/' for italics.
        let text = body
            .split('|')
            .map(|l| l.trim_start_matches('/'))
            .collect::<Vec<_>>()
            .join("\n");
        cues.push(Cue {
            start_ms: a * 100,
            end_ms: end * 100,
            text,
            speaker: None,
        });
    }
    cues
}

// ---------------------------------------------------------------- LRC

fn parse_lrc(text: &str) -> Vec<Cue> {
    static R: OnceLock<Regex> = OnceLock::new();
    let tag = re(&R, r"\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]");
    let mut offset_ms: i64 = 0;
    let mut items: Vec<(i64, String)> = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = strip_prefix_ci(l, "[offset:") {
            if let Ok(v) = rest.trim_end_matches(']').trim().parse::<i64>() {
                offset_ms = v;
            }
            continue;
        }
        let mut times = Vec::new();
        let mut last_end = 0;
        for c in tag.captures_iter(l) {
            let m = c.get(0).unwrap();
            if m.start() != last_end {
                break;
            }
            last_end = m.end();
            let min: i64 = c[1].parse().unwrap_or(0);
            let sec: i64 = c[2].parse().unwrap_or(0);
            let frac = c.get(3).map(|f| {
                let d = f.as_str();
                let v: i64 = d.parse().unwrap_or(0);
                match d.len() {
                    1 => v * 100,
                    2 => v * 10,
                    _ => v,
                }
            });
            times.push((min * 60 + sec) * 1000 + frac.unwrap_or(0));
        }
        if times.is_empty() {
            continue;
        }
        let body = l[last_end..].trim().to_string();
        // Strip enhanced LRC word timing like <00:01.20>.
        static W: OnceLock<Regex> = OnceLock::new();
        let w = re(&W, r"<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>");
        let body = w.replace_all(&body, "").trim().to_string();
        for t in times {
            items.push((t - offset_ms, body.clone()));
        }
    }
    items.sort_by_key(|i| i.0);
    let mut cues = Vec::new();
    for idx in 0..items.len() {
        let (start, ref body) = items[idx];
        if body.is_empty() {
            // An empty timed line marks the end of the previous line.
            continue;
        }
        let next = items.get(idx + 1).map(|n| n.0);
        let end = match next {
            Some(n) if n > start => n.min(start + 10_000),
            _ => start + 5_000,
        };
        cues.push(Cue {
            start_ms: start.max(0),
            end_ms: end.max(0),
            text: body.clone(),
            speaker: None,
        });
    }
    cues
}

// ---------------------------------------------------------------- SAMI

fn parse_sami(text: &str) -> Vec<Cue> {
    static S: OnceLock<Regex> = OnceLock::new();
    let sync = re(&S, r#"(?i)<sync\s+[^>]*?start\s*=\s*["']?(\d+)["']?[^>]*>"#);
    let body_start = text.to_ascii_lowercase().find("<body").unwrap_or(0);
    let body = &text[body_start..];
    let marks: Vec<(usize, usize, i64)> = sync
        .captures_iter(body)
        .filter_map(|c| {
            let m = c.get(0)?;
            Some((m.start(), m.end(), c[1].parse().ok()?))
        })
        .collect();
    let mut cues = Vec::new();
    for (idx, (_, end_tag, start)) in marks.iter().enumerate() {
        let next_pos = marks.get(idx + 1).map(|m| m.0).unwrap_or(body.len());
        let chunk = &body[*end_tag..next_pos];
        let chunk = chunk.split("</BODY>").next().unwrap_or(chunk);
        let chunk = chunk.split("</body>").next().unwrap_or(chunk);
        let txt = html_to_text(chunk);
        if txt.trim().is_empty() {
            continue;
        }
        let end = marks.get(idx + 1).map(|m| m.2).unwrap_or(start + 4000);
        cues.push(Cue {
            start_ms: *start,
            end_ms: end,
            text: txt,
            speaker: None,
        });
    }
    cues
}

/// Convert an HTML or XML fragment into plain text with `\n` for `<br>`.
pub(crate) fn html_to_text(s: &str) -> String {
    static BR: OnceLock<Regex> = OnceLock::new();
    let br = re(&BR, r"(?i)<br\s*/?>|<tt:br\s*/?>");
    static TAG: OnceLock<Regex> = OnceLock::new();
    let tag = re(&TAG, r"<[^>]*>");
    let s = br.replace_all(s, "\n");
    let s = tag.replace_all(&s, "");
    let s = decode_entities(&s);
    let lines: Vec<String> = s
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect();
    lines.join("\n")
}

pub(crate) fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        if let Some(semi) = after[..after.len().min(12)].find(';') {
            let ent = &after[1..semi];
            let rep = match ent {
                "amp" => Some("&".to_string()),
                "lt" => Some("<".to_string()),
                "gt" => Some(">".to_string()),
                "quot" => Some("\"".to_string()),
                "apos" => Some("'".to_string()),
                "nbsp" => Some(" ".to_string()),
                _ => {
                    let num = if let Some(h) =
                        ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X"))
                    {
                        u32::from_str_radix(h, 16).ok()
                    } else if let Some(d) = ent.strip_prefix('#') {
                        d.parse().ok()
                    } else {
                        None
                    };
                    num.and_then(char::from_u32).map(|c| c.to_string())
                }
            };
            if let Some(r) = rep {
                out.push_str(&r);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &after[1..];
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------- TTML / DFXP

fn parse_ttml(text: &str) -> Result<Vec<Cue>, ParseError> {
    let lower = text.to_ascii_lowercase();
    if !lower.contains("<tt") {
        return Err(ParseError::Corrupt("missing tt root".into()));
    }
    let frame_rate: f64 = attr_value(text, "ttp:frameRate")
        .and_then(|v| v.parse().ok())
        .unwrap_or(30.0);
    let tick_rate: f64 = attr_value(text, "ttp:tickRate")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0);
    static P: OnceLock<Regex> = OnceLock::new();
    let p = re(&P, r"(?s)<(?:tt:)?p\b([^>]*)>(.*?)</(?:tt:)?p>");
    let mut cues = Vec::new();
    for c in p.captures_iter(text) {
        let attrs = &c[1];
        let inner = &c[2];
        let begin = attr_in(attrs, "begin").and_then(|v| ttml_time(&v, frame_rate, tick_rate));
        let end = attr_in(attrs, "end").and_then(|v| ttml_time(&v, frame_rate, tick_rate));
        let dur = attr_in(attrs, "dur").and_then(|v| ttml_time(&v, frame_rate, tick_rate));
        let Some(b) = begin else { continue };
        let e = match (end, dur) {
            (Some(e), _) => e,
            (None, Some(d)) => b + d,
            _ => b + 3000,
        };
        cues.push(Cue {
            start_ms: b,
            end_ms: e,
            text: html_to_text(inner),
            speaker: None,
        });
    }
    // Self closing paragraphs carry no text, so they are ignored.
    Ok(cues)
}

fn attr_value(text: &str, name: &str) -> Option<String> {
    let pat = format!(r#"{}\s*=\s*["']([^"']*)["']"#, regex::escape(name));
    Regex::new(&pat)
        .ok()?
        .captures(text)
        .map(|c| c[1].to_string())
}

fn attr_in(attrs: &str, name: &str) -> Option<String> {
    let pat = format!(r#"(?:^|\s){}\s*=\s*["']([^"']*)["']"#, regex::escape(name));
    Regex::new(&pat)
        .ok()?
        .captures(attrs)
        .map(|c| c[1].to_string())
}

/// TTML time expressions: clock time or offset time.
fn ttml_time(v: &str, frame_rate: f64, tick_rate: f64) -> Option<i64> {
    let v = v.trim();
    if v.contains(':') {
        let parts: Vec<&str> = v.split(':').collect();
        if parts.len() == 4 {
            // hh:mm:ss:frames
            let h: f64 = parts[0].parse().ok()?;
            let m: f64 = parts[1].parse().ok()?;
            let s: f64 = parts[2].parse().ok()?;
            let f: f64 = parts[3].parse().ok()?;
            return Some((((h * 60.0 + m) * 60.0 + s + f / frame_rate) * 1000.0).round() as i64);
        }
        return parse_clock(v);
    }
    let split = v.find(|c: char| c.is_ascii_alphabetic())?;
    let (num, unit) = v.split_at(split);
    let n: f64 = num.parse().ok()?;
    let ms = match unit {
        "h" => n * 3_600_000.0,
        "m" => n * 60_000.0,
        "s" => n * 1000.0,
        "ms" => n,
        "f" => n * 1000.0 / frame_rate,
        "t" => n * 1000.0 / tick_rate,
        _ => return None,
    };
    Some(ms.round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_parsing() {
        assert_eq!(parse_clock("00:00:01,000"), Some(1000));
        assert_eq!(parse_clock("1:02:03.5"), Some(3_723_500));
        assert_eq!(parse_clock("00:04.000"), Some(4000));
        assert_eq!(parse_clock("0:00:01.25"), Some(1250));
    }

    #[test]
    fn ttml_offsets() {
        assert_eq!(ttml_time("1.5s", 30.0, 1.0), Some(1500));
        assert_eq!(ttml_time("250ms", 30.0, 1.0), Some(250));
        assert_eq!(ttml_time("10000000t", 30.0, 10_000_000.0), Some(1000));
        assert_eq!(ttml_time("00:00:01:15", 30.0, 1.0), Some(1500));
    }

    #[test]
    fn entities() {
        assert_eq!(
            decode_entities("Tom &amp; Jerry &#39;x&#x27;"),
            "Tom & Jerry 'x'"
        );
    }
}
