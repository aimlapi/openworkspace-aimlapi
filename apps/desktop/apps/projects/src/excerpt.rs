//! What a message says, short enough for a card: without the marks that format it, and on two lines.

use gpui::{Pixels, SharedString, Window, px};

const LINES: usize = 2;

/// The words as far as two lines of this width hold them, with an ellipsis where they are cut. The text's own ellipsis
/// adds up the widths of single letters, which is a few pixels off, so that it can fall behind the end of a line.
pub fn two_lines(text: &str, width: Pixels, window: &Window) -> SharedString {
    let style = window.text_style();
    let size = style.font_size.to_pixels(window.rem_size());
    let fits = |text: &SharedString| {
        let runs = [style.to_run(text.len())];
        let lines = window
            .text_system()
            .shape_text(text.clone(), size, &runs, Some(width), None);
        lines.is_ok_and(|lines| {
            let lines = lines.iter().map(|line| line.wrap_boundaries().len() + 1);
            lines.sum::<usize>() <= LINES
        })
    };
    let whole = SharedString::from(text.to_owned());
    if width <= px(0.) || fits(&whole) {
        return whole;
    }
    let ends: Vec<_> = text.char_indices().map(|(at, _)| at).collect();
    let cut = |at: usize| SharedString::from(format!("{}\u{2026}", text[..ends[at]].trim_end()));
    let (mut held, mut over) = (0, ends.len());
    while over - held > 1 {
        let middle = (held + over) / 2;
        if fits(&cut(middle)) {
            held = middle;
        } else {
            over = middle;
        }
    }
    cut(held)
}

/// A message in one run of words: without the marks that format it, and its lines one after the other.
pub fn plain(text: &str) -> String {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let lines = lines.map(|line| {
        let line = line.trim_start_matches(['#', '>']).trim_start();
        ["- ", "* ", "+ ", "\u{2022} "]
            .iter()
            .find_map(|mark| line.strip_prefix(mark))
            .unwrap_or(line)
    });
    let mut words = lines.collect::<Vec<_>>().join(" ");
    for mark in ["**", "__", "~~", "`", "*", "_", "~"] {
        words = unmarked(&words, mark);
    }
    words
}

/// Drops a mark where it opens before a word and closes after one. A star between numbers or an underscore in a name
/// is no mark, and stays.
fn unmarked(text: &str, mark: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(mark) {
        let (before, after) = (&rest[..at], &rest[at + mark.len()..]);
        let opens = !before.ends_with(|last: char| last.is_ascii_alphanumeric());
        let inside = after.find(mark).map(|end| &after[..end]);
        let inside = inside.filter(|inside| {
            opens && !inside.is_empty() && !inside.starts_with(' ') && !inside.ends_with(' ')
        });
        plain.push_str(before);
        match inside {
            Some(inside) => {
                plain.push_str(inside);
                rest = &after[inside.len() + mark.len()..];
            }
            None => {
                plain.push_str(mark);
                rest = after;
            }
        }
    }
    plain + rest
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn a_message_is_told_without_its_marks() {
        let list =
            "Outcome: *as planned*\n1. Freeze at 18:00\n2. `main` only\n\n- **no** exceptions";
        let told = "Outcome: as planned 1. Freeze at 18:00 2. main only no exceptions";
        assert_eq!(plain(list), told);
        assert_eq!(
            plain("release_note_v2 costs 3 * 4 * 5"),
            "release_note_v2 costs 3 * 4 * 5"
        );
        assert_eq!(plain("_late_ and ~gone~"), "late and gone");
        assert_eq!(plain("a lone * star"), "a lone * star");
    }
}
