//! Output file naming.

use std::path::{Path, PathBuf};

/// Two and three letter language codes that often end a subtitle file stem.
const LANG_SUFFIXES: &[&str] = &[
    "en", "eng", "english", "fa", "fas", "per", "persian", "farsi", "ja", "jpn", "tr", "tur", "de",
    "fr", "es", "it", "ru", "ar", "zh", "ko", "pt", "nl", "pl", "sv", "no", "da", "fi", "el", "he",
    "hi", "id", "vi", "th", "uk", "cs", "hu", "ro", "bg", "sr", "hr", "sdh", "forced", "cc",
];

/// `movie.srt` becomes `movie.fa.srt`. `movie.en.srt` and `movie.eng.vtt` also become `movie.fa.srt`.
pub fn output_name(input: &Path) -> String {
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("subtitle");
    let mut base = stem.to_string();
    // Remove up to two trailing language like parts, for example `.en.sdh`.
    for _ in 0..2 {
        if let Some((head, tail)) = base.rsplit_once('.') {
            if !head.is_empty() && LANG_SUFFIXES.contains(&tail.to_ascii_lowercase().as_str()) {
                base = head.to_string();
                continue;
            }
        }
        break;
    }
    format!("{base}.fa.srt")
}

/// Full output path. `dir` overrides the folder of the input file.
pub fn output_path(input: &Path, dir: Option<&Path>) -> PathBuf {
    let folder = dir
        .map(Path::to_path_buf)
        .or_else(|| input.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    folder.join(output_name(input))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(output_name(Path::new("movie.srt")), "movie.fa.srt");
        assert_eq!(output_name(Path::new("movie.en.srt")), "movie.fa.srt");
        assert_eq!(
            output_name(Path::new("Movie.2024.eng.sdh.vtt")),
            "Movie.2024.fa.srt"
        );
        assert_eq!(
            output_name(Path::new("show.s01e01.ass")),
            "show.s01e01.fa.srt"
        );
        assert_eq!(output_name(Path::new("movie.fa.srt")), "movie.fa.srt");
    }
}
