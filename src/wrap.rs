//! Line wrapping for Persian subtitle text.

/// Visible length of a line. ZWNJ, ZWJ, bidi marks and combining marks do not count.
pub fn visible_len(s: &str) -> usize {
    s.chars()
        .filter(|c| {
            let u = *c as u32;
            !matches!(u, 0x200B..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069 | 0x064B..=0x065F | 0x0670 | 0x0300..=0x036F)
        })
        .count()
}

/// Wrap one logical line to at most two lines of `max` visible characters when possible.
///
/// Words are never broken. When the text does not fit two lines, it is
/// split into two balanced lines anyway, so nothing is truncated.
pub fn wrap_two_lines(text: &str, max: usize) -> Vec<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if visible_len(&text) <= max {
        return vec![text];
    }
    let words: Vec<&str> = text.split(' ').collect();
    if words.len() < 2 {
        return vec![text];
    }
    // Try every split point and pick the most balanced one that fits.
    let mut best: Option<(usize, usize, bool)> = None; // (index, imbalance, fits)
    for i in 1..words.len() {
        let a = words[..i].join(" ");
        let b = words[i..].join(" ");
        let (la, lb) = (visible_len(&a), visible_len(&b));
        let fits = la <= max && lb <= max;
        let imbalance = la.abs_diff(lb);
        let better = match best {
            None => true,
            Some((_, bi, bf)) => (fits && !bf) || (fits == bf && imbalance < bi),
        };
        if better {
            best = Some((i, imbalance, fits));
        }
    }
    let (i, _, _) = best.unwrap();
    vec![words[..i].join(" "), words[i..].join(" ")]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_stays_one_line() {
        assert_eq!(wrap_two_lines("سلام دوست من", 42), vec!["سلام دوست من"]);
    }

    #[test]
    fn long_splits_without_breaking_words() {
        let t = "این یک جمله خیلی طولانی است که باید به دو خط تقسیم شود تا خوانا بماند";
        let lines = wrap_two_lines(t, 42);
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|l| visible_len(l) <= 42));
        assert_eq!(lines.join(" "), t);
    }

    #[test]
    fn zwnj_not_counted() {
        assert_eq!(visible_len("می\u{200c}روم"), 5);
    }
}
