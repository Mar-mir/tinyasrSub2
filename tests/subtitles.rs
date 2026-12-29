use std::path::Path;
use tinyasrsub::subtitle::{self, srt_writer, Cue, Format, ParseError, ParseOptions, ParseWarning};

fn parse(name: &str) -> subtitle::ParsedFile {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/samples")
        .join(name);
    subtitle::parse_path(&p, ParseOptions::default()).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn times(f: &subtitle::ParsedFile) -> Vec<(i64, i64)> {
    f.cues.iter().map(|c| (c.start_ms, c.end_ms)).collect()
}

#[test]
fn srt_with_bom_and_crlf() {
    let f = parse("sample_bom_crlf.srt");
    assert_eq!(f.format, Format::Srt);
    assert_eq!(f.cues.len(), 5);
    assert_eq!(f.cues[0].text, "Hey, are you coming tonight?");
    assert_eq!(f.cues[1].text, "- I don't know.\n- Come on!");
    assert_eq!(f.cues[3].text, "");
    assert_eq!(times(&f)[2], (6500, 8000));
}

#[test]
fn srt_utf16_and_legacy() {
    assert_eq!(parse("sample_utf16le.srt").cues.len(), 2);
    assert_eq!(parse("sample_utf16be.srt").cues[0].text, "Good morning.");
    let cp = parse("sample_cp1252.srt");
    assert_eq!(
        cp.cues[0].text,
        "Caf\u{e9} au lait, s\u{2019}il vous pla\u{ee}t."
    );
    assert!(matches!(cp.warnings[0], ParseWarning::LegacyEncoding(_)));
}

#[test]
fn ass_with_override_tags() {
    let f = parse("sample.ass");
    assert_eq!(f.format, Format::Ass);
    assert_eq!(f.cues.len(), 4);
    assert_eq!(f.cues[0].speaker.as_deref(), Some("John"));
    assert_eq!(
        times(&f),
        vec![(1000, 3500), (4000, 6000), (6000, 7000), (7500, 9000)]
    );
    let p = tinyasrsub::textprep::prepare(&f.cues[0].text, f.format);
    assert_eq!(
        tinyasrsub::textprep::clean_markup(&f.cues[0].text, f.format),
        "Where are you going?"
    );
    assert!(!p.is_empty());
    assert!(tinyasrsub::textprep::prepare(&f.cues[2].text, f.format).is_empty());
}

#[test]
fn ssa() {
    let f = parse("sample.ssa");
    assert_eq!(f.format, Format::Ssa);
    assert_eq!(times(&f), vec![(1000, 2500), (3000, 5000)]);
}

#[test]
fn vtt_with_cue_settings() {
    let f = parse("sample.vtt");
    assert_eq!(f.format, Format::Vtt);
    assert_eq!(f.cues.len(), 3);
    assert_eq!(f.cues[0].speaker.as_deref(), Some("Roger"));
    assert_eq!(times(&f), vec![(1000, 3500), (4000, 6000), (6500, 8000)]);
}

#[test]
fn sbv() {
    let f = parse("sample.sbv");
    assert_eq!(f.format, Format::Sbv);
    assert_eq!(times(&f), vec![(1000, 3500), (4000, 6000)]);
}

#[test]
fn ttml_and_xml() {
    let f = parse("sample.ttml");
    assert_eq!(f.format, Format::Ttml);
    assert_eq!(f.cues[1].text, "It's raining\nagain.");
    assert_eq!(times(&f), vec![(1000, 3500), (4000, 6000)]);
    assert_eq!(parse("sample_ttml.xml").format, Format::Ttml);
}

#[test]
fn dfxp() {
    let f = parse("sample.dfxp");
    assert_eq!(f.format, Format::Dfxp);
    assert_eq!(times(&f), vec![(1000, 3500), (4000, 6000)]);
}

#[test]
fn sami() {
    let f = parse("sample.smi");
    assert_eq!(f.format, Format::Sami);
    assert_eq!(f.cues.len(), 2);
    assert_eq!(f.cues[1].text, "Let's dance.\nRight now.");
    assert_eq!(times(&f), vec![(1000, 3500), (4000, 6000)]);
}

#[test]
fn microdvd_with_declared_fps() {
    let f = parse("sample_microdvd.sub");
    assert_eq!(f.format, Format::MicroDvd);
    assert!(f.warnings.is_empty());
    assert_eq!(times(&f), vec![(1000, 3480), (4000, 6000)]);
    assert_eq!(f.cues[1].text, "Yes.\nI'm here.");
}

#[test]
fn microdvd_without_fps_warns() {
    let f = parse("sample_microdvd_nofps.sub");
    assert_eq!(f.warnings, vec![ParseWarning::AssumedFrameRate(23.976)]);
    assert_eq!(f.cues[0].start_ms, 1001);
}

#[test]
fn subviewer_with_sub_extension() {
    let f = parse("sample_subviewer.sub");
    assert_eq!(f.format, Format::SubViewer);
    assert_eq!(f.cues[1].text, "Loud and clear.\nOver.");
    assert_eq!(times(&f), vec![(1000, 3500), (4000, 6000)]);
}

#[test]
fn mpl2() {
    let f = parse("sample.mpl");
    assert_eq!(f.format, Format::Mpl2);
    assert_eq!(times(&f), vec![(1000, 3500), (4000, 6000)]);
    assert_eq!(f.cues[1].text, "How are you?\nFine.");
}

#[test]
fn lrc() {
    let f = parse("sample.lrc");
    assert_eq!(f.format, Format::Lrc);
    assert_eq!(times(&f), vec![(1000, 4500), (4500, 8000)]);
}

#[test]
fn rejects_plain_text() {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples/not_a_subtitle.txt");
    assert_eq!(
        subtitle::parse_path(&p, ParseOptions::default()).unwrap_err(),
        ParseError::UnsupportedFormat
    );
    assert_eq!(
        subtitle::parse_bytes(b"  \n ", Some("srt"), ParseOptions::default()).unwrap_err(),
        ParseError::Empty
    );
    assert_eq!(
        subtitle::parse_bytes(
            b"<html><body>hi</body></html>",
            Some("xml"),
            ParseOptions::default()
        )
        .unwrap_err(),
        ParseError::UnsupportedFormat
    );
}

#[test]
fn malformed_input_does_not_panic() {
    let junk: &[&[u8]] = &[
        b"1\n00:00:01,000 --> \nbroken\n",
        b"{a}{b}x\n{1}{}\n",
        b"[Events]\nDialogue: nope\n",
        b"WEBVTT\n\n99:99.999 --> x\n",
        b"<tt><p begin=\"x\">a</p>",
        b"\xff\xfe\x00",
        b"[00:xx]\n[1:2.3]a",
        b"<SAMI><SYNC Start=abc>",
    ];
    for j in junk {
        let _ = subtitle::parse_bytes(j, None, ParseOptions::default());
    }
}

#[test]
fn missing_and_wrong_srt_indexes() {
    let s = b"00:00:01,000 --> 00:00:02,000\nNo index\n\n7\n00:00:03,000 --> 00:00:04,000\nWrong index\n3\n00:00:05,000 --> 00:00:06,000\nNo blank line before\n";
    let f = subtitle::parse_bytes(s, Some("srt"), ParseOptions::default()).unwrap();
    assert_eq!(f.cues.len(), 3);
    assert_eq!(f.cues[1].text, "Wrong index");
}

#[test]
fn overlapping_cues_are_kept() {
    let s = b"1\n00:00:01,000 --> 00:00:05,000\nA\n\n2\n00:00:02,000 --> 00:00:03,000\nB\n";
    let f = subtitle::parse_bytes(s, Some("srt"), ParseOptions::default()).unwrap();
    assert_eq!(times(&f), vec![(1000, 5000), (2000, 3000)]);
}

#[test]
fn srt_writer_rules() {
    let cues = vec![
        Cue {
            start_ms: 1000,
            end_ms: 3500,
            text: "سلام".into(),
            speaker: None,
        },
        Cue {
            start_ms: 4000,
            end_ms: 6000,
            text: "خط اول\nخط دوم".into(),
            speaker: None,
        },
        Cue {
            start_ms: 7000,
            end_ms: 8000,
            text: "".into(),
            speaker: None,
        },
        Cue {
            start_ms: 3_723_456,
            end_ms: 3_724_000,
            text: "آخر".into(),
            speaker: None,
        },
    ];
    let bytes = srt_writer::write_srt(&cues, Some("#FFA500"));
    assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);
    let s = std::str::from_utf8(&bytes[3..]).unwrap();
    assert!(
        !s.replace("\r\n", "").contains('\n'),
        "only CRLF line endings"
    );
    assert!(s.starts_with(
        "1\r\n00:00:01,000 --> 00:00:03,500\r\n<font color=\"#FFA500\">سلام</font>\r\n\r\n"
    ));
    assert!(s.contains("<font color=\"#FFA500\">خط اول\r\nخط دوم</font>"));
    assert!(s.contains("4\r\n01:02:03,456 --> 01:02:04,000\r\n"));
    // Every non empty cue has exactly one opening and one closing tag.
    assert_eq!(s.matches("<font color=\"#FFA500\">").count(), 3);
    assert_eq!(s.matches("</font>").count(), 3);
    // Round trip keeps cue count and times.
    let back = subtitle::parse_bytes(&bytes, Some("srt"), ParseOptions::default()).unwrap();
    assert_eq!(back.cues.len(), 4);
    assert_eq!(back.cues[3].start_ms, 3_723_456);
}

#[test]
fn srt_writer_renumbers_from_one() {
    let f = parse("sample_bom_crlf.srt");
    let bytes = srt_writer::write_srt(&f.cues, None);
    let s = String::from_utf8_lossy(&bytes[3..]).to_string();
    let idx: Vec<&str> = s
        .split("\r\n\r\n")
        .filter(|b| !b.trim().is_empty())
        .map(|b| b.lines().next().unwrap())
        .collect();
    assert_eq!(idx, vec!["1", "2", "3", "4", "5"]);
    assert!(!s.contains("<font"));
}
