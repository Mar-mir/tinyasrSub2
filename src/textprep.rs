//! Text preparation before translation and cleanup after it.

use crate::subtitle::Format;
use regex::Regex;
use std::sync::OnceLock;

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}

/// One piece of a cue after preparation.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    /// Text that goes through the model. `tokens` are protected strings
    /// that were replaced by `<a href="N" />` placeholders in `text`.
    Translate {
        text: String,
        tokens: Vec<String>,
        html: bool,
    },
    /// Text that passes through unchanged (sound descriptions, music, symbols).
    Keep(String),
}

/// A logical output line made of pieces, with an optional speaker dash prefix.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    pub dash: bool,
    pub pieces: Vec<Piece>,
}

/// Prepared cue text.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Prepared {
    pub units: Vec<Unit>,
}

impl Prepared {
    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }
    /// True when nothing in the cue needs the model.
    pub fn passthrough_only(&self) -> bool {
        self.units
            .iter()
            .all(|u| u.pieces.iter().all(|p| matches!(p, Piece::Keep(_))))
    }
}

/// Remove ASS override blocks and drawing commands.
pub fn strip_ass(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut drawing = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            let mut block = String::new();
            for d in chars.by_ref() {
                if d == '}' {
                    break;
                }
                block.push(d);
            }
            // \p1..\p9 starts drawing mode, \p0 ends it.
            static P: OnceLock<Regex> = OnceLock::new();
            let p = re(&P, r"\\p(\d+)");
            if let Some(cap) = p.captures_iter(&block).last() {
                drawing = &cap[1] != "0";
            }
            continue;
        }
        if !drawing {
            out.push(c);
        }
    }
    out
}

/// Remove HTML like tags such as `<i>`, `<font>`, `<v Name>`, `<c.cls>` and timestamps.
pub fn strip_tags(s: &str) -> String {
    static T: OnceLock<Regex> = OnceLock::new();
    let t = re(
        &T,
        r"</?[A-Za-z][^<>]*>|</?[A-Za-z]>|<\d{1,2}:\d{2}[:.\d]*>",
    );
    t.replace_all(s, "").into_owned()
}

/// Remove `{\an8}` style tags that sometimes appear in SRT files and MicroDVD codes.
fn strip_brace_codes(s: &str) -> String {
    static B: OnceLock<Regex> = OnceLock::new();
    let b = re(&B, r"\{\\[^}]*\}");
    b.replace_all(s, "").into_owned()
}

/// Clean cue text for translation according to the input format.
pub fn clean_markup(text: &str, format: Format) -> String {
    let s = match format {
        Format::Ass | Format::Ssa => strip_ass(text),
        _ => strip_brace_codes(text),
    };
    let s = strip_tags(&s);
    let s = crate::subtitle::html_entities(&s);
    s.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_dash_line(l: &str) -> bool {
    let t = l.trim_start();
    t.starts_with("- ")
        || t.starts_with("-") && t.chars().nth(1).is_some_and(|c| c.is_alphabetic())
        || t.starts_with('–')
        || t.starts_with('—')
}

fn strip_dash(l: &str) -> &str {
    l.trim_start()
        .trim_start_matches(['-', '–', '—'])
        .trim_start()
}

/// Build the prepared form of a cue.
pub fn prepare(text: &str, format: Format) -> Prepared {
    let clean = clean_markup(text, format);
    if clean.is_empty() {
        return Prepared::default();
    }
    let lines: Vec<&str> = clean.lines().collect();
    let dash_count = lines.iter().filter(|l| is_dash_line(l)).count();
    let mut units = Vec::new();
    if dash_count >= 2
        || (dash_count >= 1
            && lines.len() > 1
            && is_dash_line(lines[0]) == false
            && dash_count == lines.len() - 1)
    {
        // Speaker change. Each dash line starts a new unit. Continuation lines join the previous unit.
        let mut cur: Option<(bool, String)> = None;
        for l in &lines {
            if is_dash_line(l) {
                if let Some((d, t)) = cur.take() {
                    units.push(make_unit(d, &t));
                }
                cur = Some((true, strip_dash(l).to_string()));
            } else {
                match cur.as_mut() {
                    Some((_, t)) => {
                        t.push(' ');
                        t.push_str(l);
                    }
                    None => cur = Some((false, l.to_string())),
                }
            }
        }
        if let Some((d, t)) = cur {
            units.push(make_unit(d, &t));
        }
    } else {
        let joined = lines.join(" ");
        let dash = dash_count == 1 && is_dash_line(lines[0]);
        let body = if dash {
            strip_dash(&joined).to_string()
        } else {
            joined
        };
        units.push(make_unit(dash, &body));
    }
    Prepared { units }
}

/// Split a line into keep and translate pieces.
fn make_unit(dash: bool, text: &str) -> Unit {
    // Sound descriptions in brackets and music sections stay as they are.
    static K: OnceLock<Regex> = OnceLock::new();
    let k = re(&K, r"\[[^\]]*\]|[♪♫♬]+[^♪♫♬]*[♪♫♬]+|[♪♫♬]+");
    let mut pieces = Vec::new();
    let mut last = 0;
    for m in k.find_iter(text) {
        let before = text[last..m.start()].trim();
        if !before.is_empty() {
            pieces.push(translate_piece(before));
        }
        pieces.push(Piece::Keep(m.as_str().to_string()));
        last = m.end();
    }
    let rest = text[last..].trim();
    if !rest.is_empty() {
        pieces.push(translate_piece(rest));
    }
    // A piece with no letters (numbers, punctuation, symbols) passes through.
    let pieces = pieces
        .into_iter()
        .map(|p| match p {
            Piece::Translate {
                ref text,
                ref tokens,
                ..
            } if tokens.is_empty() && !text.chars().any(|c| c.is_alphabetic()) => {
                Piece::Keep(text.clone())
            }
            other => other,
        })
        .collect();
    Unit { dash, pieces }
}

/// Protect URLs, emails, file names and code like tokens.
fn translate_piece(text: &str) -> Piece {
    static P: OnceLock<Regex> = OnceLock::new();
    let p = re(
        &P,
        r#"(?x)
        https?://[^\s<>"]+ |
        www\.[^\s<>"]+ |
        [A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,} |
        [A-Za-z]:\\[^\s<>"]+ |
        `[^`]+` |
        \b[A-Za-z0-9_-]+\.(?:txt|json|exe|dll|srt|ass|vtt|mp4|mkv|avi|mp3|wav|zip|rar|pdf|docx?|xlsx?|png|jpe?g|gif|html?|css|js|ts|rs|py|cpp|h|java|sh|bat|ini|cfg|xml|yaml|yml|toml|md|log)\b |
        \b[A-Za-z]+_[A-Za-z0-9_]+\b |
        \b[a-z]+[A-Z][A-Za-z0-9]*\(\)
        "#,
    );
    let mut tokens = Vec::new();
    let mut out = String::new();
    let mut last = 0;
    for m in p.find_iter(text) {
        let mut tok = m.as_str();
        // Do not swallow trailing sentence punctuation.
        while tok.len() > 1 && tok.ends_with(['.', ',', '!', '?', ';', ':', ')']) {
            tok = &tok[..tok.len() - 1];
        }
        out.push_str(&escape_html(&text[last..m.start()]));
        out.push_str(&format!("<a href=\"{}\" />", tokens.len()));
        tokens.push(tok.to_string());
        last = m.start() + tok.len();
    }
    if tokens.is_empty() {
        return Piece::Translate {
            text: text.to_string(),
            tokens,
            html: false,
        };
    }
    out.push_str(&escape_html(&text[last..]));
    Piece::Translate {
        text: out,
        tokens,
        html: true,
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Clean model output and restore protected tokens.
pub fn restore(output: &str, tokens: &[String], html: bool, source: &str) -> String {
    let mut s = output.to_string();
    if html {
        static A: OnceLock<Regex> = OnceLock::new();
        let a = re(&A, r#"<a\s+href="(\d+)"\s*/?>(?:\s*</a>)?"#);
        let mut used = vec![false; tokens.len()];
        s = a
            .replace_all(&s, |c: &regex::Captures| {
                let i: usize = c[1].parse().unwrap_or(usize::MAX);
                match tokens.get(i) {
                    Some(t) => {
                        used[i] = true;
                        t.clone()
                    }
                    None => String::new(),
                }
            })
            .into_owned();
        for (i, t) in tokens.iter().enumerate() {
            if !used[i] {
                s.push(' ');
                s.push_str(t);
            }
        }
        s = strip_tags(&s);
        s = crate::subtitle::html_entities(&s);
    } else {
        s = strip_tags(&s);
    }
    // Persian punctuation.
    s = s
        .replace('？', "؟")
        .replace('！', "!")
        .replace('、', "،")
        .replace('。', ".");
    // Quotes the source did not have are removed.
    let src_has_quotes = source.contains(['"', '«', '»', '“', '”', '\'']);
    if !src_has_quotes {
        s = s.replace(['«', '»', '“', '”', '"'], "");
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Persian or Arabic script check.
pub fn has_persian(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c as u32, 0x0600..=0x06FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ass_tags_and_drawing_removed() {
        assert_eq!(strip_ass(r"{\an8\pos(1,2)}Hello"), "Hello");
        assert_eq!(strip_ass(r"{\p1}m 0 0 l 100 0{\p0}"), "");
        assert_eq!(strip_ass(r"{\i1}Thank you{\i0} much"), "Thank you much");
    }

    #[test]
    fn tags_removed() {
        assert_eq!(
            strip_tags("<i>Hi</i> <font color=\"#fff\">there</font>"),
            "Hi there"
        );
        assert_eq!(strip_tags("<v Roger>Hello</v>"), "Hello");
    }

    #[test]
    fn dashes_split_speakers() {
        let p = prepare("- I don't know.\n- Come on!", Format::Srt);
        assert_eq!(p.units.len(), 2);
        assert!(p.units.iter().all(|u| u.dash));
    }

    #[test]
    fn line_breaks_join() {
        let p = prepare("I told you\nnot to touch it.", Format::Srt);
        assert_eq!(p.units.len(), 1);
        assert_eq!(
            p.units[0].pieces,
            vec![Piece::Translate {
                text: "I told you not to touch it.".into(),
                tokens: vec![],
                html: false
            }]
        );
    }

    #[test]
    fn music_and_sound_pass_through() {
        assert!(prepare("♪ La la la ♪", Format::Srt).passthrough_only());
        assert!(prepare("[door slams]", Format::Vtt).passthrough_only());
        assert!(prepare("...", Format::Srt).passthrough_only());
    }

    #[test]
    fn urls_are_protected() {
        let p = prepare("Visit https://example.com today.", Format::Srt);
        match &p.units[0].pieces[0] {
            Piece::Translate { text, tokens, html } => {
                assert!(html);
                assert_eq!(tokens, &vec!["https://example.com".to_string()]);
                assert!(text.contains("<a href=\"0\" />"));
            }
            _ => panic!(),
        }
        let r = restore(
            "به <a href=\"0\" /> سر بزن.",
            &["https://example.com".into()],
            true,
            "x",
        );
        assert!(r.contains("https://example.com"));
    }

    #[test]
    fn added_quotes_removed() {
        assert_eq!(restore("«سلام»", &[], false, "Hello"), "سلام");
        assert_eq!(restore("«نه»", &[], false, "He said \"no\""), "«نه»");
    }
}
