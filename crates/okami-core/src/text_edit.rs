//! Primitivas compartilhadas de edição de texto por grafemas Unicode (NFD, emojis ZWJ).

use unicode_segmentation::UnicodeSegmentation;

/// Retorna o índice de byte do início do grafema anterior a `pos`.
pub fn prev_grapheme_boundary(s: &str, pos: usize) -> usize {
    let clamped = pos.min(s.len());
    s[..clamped]
        .grapheme_indices(true)
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

/// Retorna o índice de byte do fim do grafema a partir de `pos`.
pub fn next_grapheme_boundary(s: &str, pos: usize) -> usize {
    let clamped = pos.min(s.len());
    if clamped >= s.len() {
        return s.len();
    }
    let mut it = s[clamped..].grapheme_indices(true);
    let _ = it.next();
    it.next().map(|(i, _)| clamped + i).unwrap_or(s.len())
}

/// Apaga um grafema completo imediatamente antes de `pos`, retornando o novo `pos`.
pub fn backspace_grapheme(s: &mut String, pos: usize) -> usize {
    let clamped = pos.min(s.len());
    if clamped == 0 {
        return 0;
    }
    let start = prev_grapheme_boundary(s, clamped);
    s.drain(start..clamped);
    start
}

/// Apaga o último segmento/palavra antes de `pos` (equivalente a `Ctrl+Backspace`).
pub fn backspace_word(s: &mut String, pos: usize) -> usize {
    let clamped = pos.min(s.len());
    if clamped == 0 {
        return 0;
    }
    let mut start = clamped;
    while start > 0 {
        let prev = prev_grapheme_boundary(s, start);
        if s[prev..start].chars().all(char::is_whitespace) {
            start = prev;
        } else {
            break;
        }
    }
    while start > 0 {
        let prev = prev_grapheme_boundary(s, start);
        if s[prev..start].chars().any(char::is_whitespace) {
            break;
        }
        start = prev;
    }
    s.drain(start..clamped);
    start
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grapheme_backspace_handles_nfd_and_zwj_emoji() {
        // "e" + combining acute accent + family ZWJ emoji
        let mut s = "cafe\u{0301} 👨‍👩‍👧".to_string();
        let len = s.len();
        let pos = backspace_grapheme(&mut s, len);
        assert_eq!(s, "cafe\u{0301} ");
        let pos = backspace_grapheme(&mut s, pos);
        assert_eq!(s, "cafe\u{0301}");
        let pos = backspace_grapheme(&mut s, pos);
        assert_eq!(s, "caf");
        assert_eq!(pos, 3);
    }

    #[test]
    fn backspace_word_removes_last_segment() {
        let mut s = "olá mundo   ".to_string();
        let pos = s.len();
        let pos = backspace_word(&mut s, pos);
        assert_eq!(s, "olá ");
        assert_eq!(pos, s.len());
    }
}
