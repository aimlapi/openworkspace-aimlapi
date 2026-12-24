//! One line of text that ends with an ellipsis exactly where its room ends.
//!
//! The framework's own `truncate` adds up the widths of the single letters to find that place. The Mac draws a
//! full-width comma that stands alone at half its width, so a Chinese line would end in the middle of a letter and say
//! nothing of what is missing. This one measures the line as it is drawn.

use gpui::{
    App, Bounds, Div, Element, ElementId, FontWeight, GlobalElementId, Hsla, InspectorElementId,
    LayoutId, Pixels, ShapedLine, SharedString, Style, TextRun, TextStyle, Window, div, prelude::*,
    px, size,
};
use std::{ops::Range, panic::Location};

/// More than any window has room for in one line.
const MOST: usize = 400;

/// Words of a line that look alike.
#[derive(Clone)]
pub struct Said {
    text: String,
    weight: Option<FontWeight>,
    ink: Option<Hsla>,
    ground: Option<Hsla>,
}
impl Said {
    pub fn new(text: &str) -> Self {
        // A line has no breaks, and what cannot be seen is not measured either.
        let text = text.replace(['\n', '\r'], " ");
        Self {
            text: text.chars().take(MOST).collect(),
            weight: None,
            ink: None,
            ground: None,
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
    pub fn ground(mut self, ground: Hsla) -> Self {
        self.ground = Some(ground);
        self
    }
}

/// A text in one line, as wide as it is or as its room allows. What it stands in must be able to become narrower than
/// the text: `min_w_0`, or `truncate` as before.
pub fn cut(text: impl Into<SharedString>) -> Cut {
    Cut(vec![Said::new(&text.into())])
}
/// The same of words that look different.
pub fn cut_of(words: impl IntoIterator<Item = Said>) -> Cut {
    Cut(words.into_iter().collect())
}

/// The same with some places of the text set off by a look, such as the words that were searched for.
pub fn cut_lit(
    text: &str,
    places: impl IntoIterator<Item = Range<usize>>,
    look: impl Fn(Said) -> Said,
) -> Cut {
    let (mut words, mut from) = (vec![], 0);
    for place in places {
        words.push(Said::new(&text[from..place.start]));
        words.push(look(Said::new(&text[place.clone()])));
        from = place.end;
    }
    words.push(Said::new(&text[from..]));
    cut_of(words)
}
/// The same as what takes the room that is left in a row.
pub fn line(words: impl IntoIterator<Item = Said>) -> Div {
    div().flex_1().min_w_0().child(cut_of(words))
}

pub struct Cut(Vec<Said>);

impl Cut {
    fn said(&self) -> String {
        self.0.iter().map(|words| words.text.as_str()).collect()
    }
}

impl Element for Cut {
    type RequestLayoutState = TextStyle;
    type PrepaintState = ShapedLine;

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, TextStyle) {
        let style = window.text_style();
        let (words, said, look) = (self.0.clone(), self.said(), style.clone());
        let layout =
            window.request_measured_layout(Style::default(), move |known, room, window, _| {
                let line = whole(&words, &said, &look, window);
                let width = line.width().ceil();
                let width = known.width.unwrap_or(match room.width {
                    gpui::AvailableSpace::Definite(room) => width.min(room),
                    gpui::AvailableSpace::MinContent => px(0.),
                    gpui::AvailableSpace::MaxContent => width,
                });
                size(width, look.line_height_in_pixels(window.rem_size()))
            });
        (layout, style)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        style: &mut TextStyle,
        window: &mut Window,
        _: &mut App,
    ) -> ShapedLine {
        let said = self.said();
        let line = whole(&self.0, &said, style, window);
        let room = bounds.size.width;
        if line.width() <= room + px(0.5) {
            return line;
        }
        let size = style.font_size.to_pixels(window.rem_size());
        let text = window.text_system();
        let dots = text.shape_line("…".into(), size, &[style.to_run("…".len())], None);
        let end = line.index_for_x((room - dots.width()).max(px(0.)));
        let end = said[..end.unwrap_or(said.len())].trim_end().len();
        let short = format!("{}…", &said[..end]);
        text.shape_line(short.into(), size, &runs(&self.0, end, "…", style), None)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        style: &mut TextStyle,
        line: &mut ShapedLine,
        window: &mut Window,
        cx: &mut App,
    ) {
        let height = style.line_height_in_pixels(window.rem_size());
        let room = Some(bounds.size.width);
        let _ = line.paint_background(bounds.origin, height, style.text_align, room, window, cx);
        let _ = line.paint(bounds.origin, height, style.text_align, room, window, cx);
    }
}

fn whole(words: &[Said], said: &str, style: &TextStyle, window: &Window) -> ShapedLine {
    let size = style.font_size.to_pixels(window.rem_size());
    let runs = runs(words, said.len(), "", style);
    let text = said.to_owned().into();
    window.text_system().shape_line(text, size, &runs, None)
}

/// How the letters up to a place look, and what is put after them.
fn runs(words: &[Said], end: usize, after: &str, style: &TextStyle) -> Vec<TextRun> {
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
        run.background_color = words.ground.or(run.background_color);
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
            Said::new("Subject").weight(FontWeight::BOLD),
            Said::new("\u{ff0c}and more"),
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
        assert_eq!(Said::new("one\r\ntwo").text, "one  two");
    }
}
