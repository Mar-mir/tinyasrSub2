//! Byte to text decoding with BOM handling and legacy fallback.

/// Decode subtitle bytes into a string.
///
/// Returns the text and, when a legacy code page was guessed, the
/// name of that encoding so the result log can mention it.
pub fn decode_bytes(data: &[u8]) -> (String, Option<String>) {
    if let Some((enc, bom_len)) = encoding_rs::Encoding::for_bom(data) {
        let (text, _) = enc.decode_without_bom_handling(&data[bom_len..]);
        return (text.into_owned(), None);
    }
    if let Some(enc) = sniff_utf16(data) {
        let (text, _) = enc.decode_without_bom_handling(data);
        return (text.into_owned(), None);
    }
    if let Ok(s) = std::str::from_utf8(data) {
        return (s.to_string(), None);
    }
    let mut det = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
    det.feed(data, true);
    let enc = det.guess(None, chardetng::Utf8Detection::Allow);
    let (text, _, _) = enc.decode(data);
    (text.into_owned(), Some(enc.name().to_string()))
}

/// Detect UTF-16 without a BOM by counting zero bytes on even and odd positions.
fn sniff_utf16(data: &[u8]) -> Option<&'static encoding_rs::Encoding> {
    let n = data.len().min(4096) & !1;
    if n < 8 {
        return None;
    }
    let (mut even0, mut odd0) = (0usize, 0usize);
    for (i, b) in data[..n].iter().enumerate() {
        if *b == 0 {
            if i % 2 == 0 {
                even0 += 1;
            } else {
                odd0 += 1;
            }
        }
    }
    let half = n / 2;
    if odd0 * 10 > half * 6 && even0 * 10 < half {
        Some(encoding_rs::UTF_16LE)
    } else if even0 * 10 > half * 6 && odd0 * 10 < half {
        Some(encoding_rs::UTF_16BE)
    } else {
        None
    }
}
