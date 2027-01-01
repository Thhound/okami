//! Utilitários de edição de texto com cursor real em índice de grafemas estendidos.
use unicode_segmentation::UnicodeSegmentation;

pub fn char_len(text: &str) -> usize {
    text.graphemes(true).count()
}

pub fn byte_index_at(text: &str, char_idx: usize) -> usize {
    if char_idx == 0 {
        return 0;
    }
    text.grapheme_indices(true)
        .nth(char_idx)
        .map(|(byte_idx, _)| byte_idx)
        .unwrap_or(text.len())
}

pub fn clamp_cursor(text: &str, cursor_pos: &mut usize) {
    let len = char_len(text);
    if *cursor_pos > len {
        *cursor_pos = len;
    }
}

pub fn insert_at_cursor(text: &mut String, cursor_pos: &mut usize, s: &str) {
    clamp_cursor(text, cursor_pos);
    let byte_idx = byte_index_at(text, *cursor_pos);
    text.insert_str(byte_idx, s);
    // Insertion can merge either neighbor with the new text.
    *cursor_pos = text
        .grapheme_indices(true)
        .take_while(|(i, _)| *i < byte_idx + s.len())
        .count();
}

pub fn backspace_at_cursor(text: &mut String, cursor_pos: &mut usize, clear_all: bool) {
    if clear_all {
        text.clear();
        *cursor_pos = 0;
        return;
    }
    clamp_cursor(text, cursor_pos);
    if *cursor_pos == 0 {
        return;
    }
    let start = byte_index_at(text, *cursor_pos - 1);
    let end = byte_index_at(text, *cursor_pos);
    text.drain(start..end);
    *cursor_pos -= 1;
    clamp_cursor(text, cursor_pos);
}

pub fn delete_at_cursor(text: &mut String, cursor_pos: &mut usize) {
    clamp_cursor(text, cursor_pos);
    let len = char_len(text);
    if *cursor_pos >= len {
        return;
    }
    let start = byte_index_at(text, *cursor_pos);
    let end = byte_index_at(text, *cursor_pos + 1);
    text.drain(start..end);
    clamp_cursor(text, cursor_pos);
}

pub fn move_left(text: &str, cursor_pos: &mut usize) {
    clamp_cursor(text, cursor_pos);
    *cursor_pos = cursor_pos.saturating_sub(1);
}

pub fn move_right(text: &str, cursor_pos: &mut usize) {
    clamp_cursor(text, cursor_pos);
    let len = char_len(text);
    if *cursor_pos < len {
        *cursor_pos += 1;
    }
}

pub fn move_home(cursor_pos: &mut usize) {
    *cursor_pos = 0;
}

pub fn move_end(text: &str, cursor_pos: &mut usize) {
    *cursor_pos = char_len(text);
}

pub fn move_word_left(text: &str, cursor_pos: &mut usize) {
    let chars: Vec<bool> = text
        .graphemes(true)
        .map(|g| g.chars().any(char::is_alphanumeric))
        .collect();
    let mut pos = (*cursor_pos).min(chars.len());
    while pos > 0 && !chars[pos - 1] {
        pos -= 1;
    }
    while pos > 0 && chars[pos - 1] {
        pos -= 1;
    }
    *cursor_pos = pos;
}

pub fn move_word_right(text: &str, cursor_pos: &mut usize) {
    let chars: Vec<bool> = text
        .graphemes(true)
        .map(|g| g.chars().any(char::is_alphanumeric))
        .collect();
    let len = chars.len();
    let mut pos = (*cursor_pos).min(len);
    while pos < len && !chars[pos] {
        pos += 1;
    }
    while pos < len && chars[pos] {
        pos += 1;
    }
    *cursor_pos = pos;
}

pub fn render_with_caret(text: &str, cursor_pos: usize) -> String {
    let byte_idx = byte_index_at(text, cursor_pos.min(char_len(text)));
    let mut out = String::with_capacity(text.len() + "▏".len());
    out.push_str(&text[..byte_idx]);
    out.push('▏');
    out.push_str(&text[byte_idx..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_move_and_caret_with_utf8_accents() {
        let mut text = "ação.txt".to_string();
        let mut cursor = char_len(&text);
        assert_eq!(cursor, 8);
        assert_eq!(render_with_caret(&text, cursor), "ação.txt▏");

        // Move left 4 times (past ".txt")
        for _ in 0..4 {
            move_left(&text, &mut cursor);
        }
        assert_eq!(cursor, 4);
        assert_eq!(render_with_caret(&text, cursor), "ação▏.txt");

        // Insert UTF-8 accented text in the middle
        insert_at_cursor(&mut text, &mut cursor, "_férias");
        assert_eq!(text, "ação_férias.txt");
        assert_eq!(cursor, 11);
        assert_eq!(render_with_caret(&text, cursor), "ação_férias▏.txt");

        // Home and insert prefix
        move_home(&mut cursor);
        assert_eq!(cursor, 0);
        assert_eq!(render_with_caret(&text, cursor), "▏ação_férias.txt");
        insert_at_cursor(&mut text, &mut cursor, "01_");
        assert_eq!(text, "01_ação_férias.txt");
        assert_eq!(cursor, 3);

        // End and move right clamps
        move_end(&text, &mut cursor);
        assert_eq!(cursor, 18);
        move_right(&text, &mut cursor);
        assert_eq!(cursor, 18);
    }

    #[test]
    fn backspace_and_delete_with_utf8_chars() {
        let mut text = "café_pão".to_string();
        let mut cursor = 4; // right after "café"
        assert_eq!(render_with_caret(&text, cursor), "café▏_pão");

        // Backspace removes 'é' (2-byte UTF-8)
        backspace_at_cursor(&mut text, &mut cursor, false);
        assert_eq!(text, "caf_pão");
        assert_eq!(cursor, 3);
        assert_eq!(render_with_caret(&text, cursor), "caf▏_pão");

        // Delete removes '_'
        delete_at_cursor(&mut text, &mut cursor);
        assert_eq!(text, "cafpão");
        assert_eq!(cursor, 3);

        // Move right onto 'ã' and delete it
        move_right(&text, &mut cursor);
        assert_eq!(render_with_caret(&text, cursor), "cafp▏ão");
        delete_at_cursor(&mut text, &mut cursor);
        assert_eq!(text, "cafpo");
        assert_eq!(cursor, 4);

        // Backspace at start is a no-op
        move_home(&mut cursor);
        backspace_at_cursor(&mut text, &mut cursor, false);
        assert_eq!(text, "cafpo");
        assert_eq!(cursor, 0);

        // Delete at end is a no-op
        move_end(&text, &mut cursor);
        delete_at_cursor(&mut text, &mut cursor);
        assert_eq!(text, "cafpo");
        assert_eq!(cursor, 5);

        // Clear all via Ctrl+Backspace
        backspace_at_cursor(&mut text, &mut cursor, true);
        assert_eq!(text, "");
        assert_eq!(cursor, 0);
    }

    #[test]
    fn ctrl_word_navigation_handles_utf8_and_separators() {
        let text = "foto_férias 2026.png";
        let mut cursor = char_len(text); // 20

        move_word_left(text, &mut cursor);
        assert_eq!(render_with_caret(text, cursor), "foto_férias 2026.▏png");

        move_word_left(text, &mut cursor);
        assert_eq!(render_with_caret(text, cursor), "foto_férias ▏2026.png");

        move_word_left(text, &mut cursor);
        assert_eq!(render_with_caret(text, cursor), "foto_▏férias 2026.png");

        move_word_left(text, &mut cursor);
        assert_eq!(render_with_caret(text, cursor), "▏foto_férias 2026.png");

        move_word_right(text, &mut cursor);
        assert_eq!(render_with_caret(text, cursor), "foto▏_férias 2026.png");

        move_word_right(text, &mut cursor);
        assert_eq!(render_with_caret(text, cursor), "foto_férias▏ 2026.png");

        move_word_right(text, &mut cursor);
        assert_eq!(render_with_caret(text, cursor), "foto_férias 2026▏.png");

        move_word_right(text, &mut cursor);
        assert_eq!(render_with_caret(text, cursor), "foto_férias 2026.png▏");
    }
}

#[test]
fn graphemes_survive_edits_and_joining() {
    let mut s = String::from("cafe");
    let mut i = 4;
    insert_at_cursor(&mut s, &mut i, "\u{301}");
    assert_eq!(i, 4);
    insert_at_cursor(&mut s, &mut i, "👨‍👩‍👧");
    assert_eq!(i, 5);
    move_left(&s, &mut i);
    assert_eq!(render_with_caret(&s, i), "cafe\u{301}▏👨‍👩‍👧");
    move_right(&s, &mut i);
    backspace_at_cursor(&mut s, &mut i, false);
    move_word_left(&s, &mut i);
    assert_eq!(i, 0);
    move_word_right(&s, &mut i);
    assert_eq!(i, 4);
    move_left(&s, &mut i);
    delete_at_cursor(&mut s, &mut i);
    assert_eq!(s, "caf");
    s = "👨👧".into();
    i = 1;
    insert_at_cursor(&mut s, &mut i, "\u{200d}");
    assert_eq!(i, 1);
    move_home(&mut i);
    delete_at_cursor(&mut s, &mut i);
    assert!(s.is_empty());
}
