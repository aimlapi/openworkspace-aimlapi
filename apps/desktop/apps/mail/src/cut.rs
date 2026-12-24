//! One line of text that ends with an ellipsis exactly where its room ends. The framework adds up the widths of the
//! single letters to find that place, and takes a full-width comma for a narrow one: a line with many of them would
//! end in the middle of a letter.

use gpui::{
    App, Bounds, Div, FontWeight, Hsla, Pixels, ShapedLine, SharedString, TextAlign, TextRun,
    TextStyle, Window, canvas, div, prelude::*, px,
};

/// More than any window has room for in one line.
const MOST: usize = 400;

/// Words of a line that look alike.
pub(crate) struct Words {
    text: String,
    weight: Option<FontWeight>,
    ink: Option<Hsla>,
}
impl Words {
    pub fn new(text: &str) -> Self {
        // A line has no breaks, and what cannot be seen is not measured either.
        let text = text.replace(['\n', '\r'], " ");
        Self {
            text: text.chars().take(MOST).collect(),
            weight: None,
            ink: None,
        }
    }
    pub fn weight(mut self, weight: FontWeight) -> Self {
        self.weight = Some(weight);
        self
    }
    pub fn ink(mut self, ink: Hsla) -> Self {
        self.ink = Some(ink);
        self
    }
}

/// The line. It takes the width there is, and is as high as the letters around it.
pub(crate) fn line(words: impl IntoIterator<Item = Words>) -> Div {
    let words: Vec<_> = words.into_iter().collect();
    let height = |window: &Window| window.text_style().line_height_in_pixels(window.rem_size());
    let said: String = words.iter().map(|words| words.text.as_str()).collect();
    div()
        .relative()
        .flex_1()
        .min_w_0()
        // Without a width of its own the line would have no height either: a space gives it that of its letters.
        .child(" ")
        .child(
            canvas(
                move |bounds, window, _| shape(&words, said.into(), bounds, window),
                move |bounds: Bounds<Pixels>,
                      line: ShapedLine,
                      window: &mut Window,
                      cx: &mut App| {
                    let height = height(window);
                    let _ = line.paint(bounds.origin, height, TextAlign::Left, None, window, cx);
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
}

fn shape(
    words: &[Words],
    said: SharedString,
    bounds: Bounds<Pixels>,
    window: &Window,
) -> ShapedLine {
    let style = window.text_style();
    let size = style.font_size.to_pixels(window.rem_size());
    let text = window.text_system();
    let whole = text.shape_line(
        said.clone(),
        size,
        &runs(words, said.len(), "", &style),
        None,
    );
    if whole.width() <= bounds.size.width + px(0.5) {
        return whole;
    }
    let dots = text.shape_line("…".into(), size, &[style.to_run("…".len())], None);
    let end = whole.index_for_x((bounds.size.width - dots.width()).max(px(0.)));
    let end = said[..end.unwrap_or(said.len())].trim_end().len();
    let cut = format!("{}…", &said[..end]);
    text.shape_line(cut.into(), size, &runs(words, end, "…", &style), None)
}

/// How the letters up to a place look, and what is put after them.
fn runs(words: &[Words], end: usize, after: &str, style: &TextStyle) -> Vec<TextRun> {
    let mut runs: Vec<TextRun> = vec![];
    let mut from = 0;
    for words in words {
        let long = words.text.len().min(end.saturating_sub(from));
        from += words.text.len();
        if long == 0 {
            continue;
        }
        let mut run = style.to_run(long);
        run.font.weight = words.weight.unwrap_or(run.font.weight);
        run.color = words.ink.unwrap_or(run.color);
        runs.push(run);
    }
    match runs.last_mut() {
        Some(last) => last.len += after.len(),
        None => runs.extend((!after.is_empty()).then(|| style.to_run(after.len()))),
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_cut_off_has_no_look() {
        let words = [
            Words::new("Subject").weight(FontWeight::BOLD),
            Words::new("\u{ff0c}and more"),
        ];
        let lengths = |end: usize, after: &str| -> Vec<usize> {
            let runs = runs(&words, end, after, &TextStyle::default());
            runs.iter().map(|run| run.len).collect()
        };
        assert_eq!(lengths(18, ""), [7, 11]);
        assert_eq!(lengths(10, "…"), [7, 6]);
        assert_eq!(lengths(4, "…"), [7]);
        assert_eq!(lengths(0, "…"), [3]);
    }

    #[test]
    fn a_line_has_no_breaks() {
        assert_eq!(Words::new("one\r\ntwo").text, "one  two");
    }
}
