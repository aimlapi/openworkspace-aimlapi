//! Draws the text of a message: paragraphs, lists, quotes and code. It can be selected across messages, and what it
//! links to can be clicked.

use crate::{
    profile::open_person,
    stickers,
    text::{self, Block, Color, EVERYONE, Inline, Mark},
    wire::Person,
};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, CursorStyle, DispatchPhase, Div, Edges, Element,
    ElementId, FontFeatures, FontStyle, FontWeight, GlobalElementId, HighlightStyle, Hitbox,
    HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, SharedString, StrikethroughStyle,
    Styled, StyledText, Subscription, TextLayout, UnderlineStyle, Window, div, fill, prelude::*,
    px,
};
use gpui_base::{TextSelectionHandle, TextSelectionRegistration, TextSelectionRun};
use gpui_component::ActiveTheme;
use ows_ui::{
    Named, Paints, Words as _, Workspace,
    look::hsla,
    open_link,
    parts::{column, row},
    people,
};
use std::{cell::Cell, ops::Range, rc::Rc};

/// The author chose one of these: what is sent names the packs' `rich-text` colors. They are drawn in a tone of the same
/// hue that can be read on the look's own ground, and black is its text color.
pub fn shade(color: Color, cx: &App) -> Hsla {
    let paint = cx.paint();
    let tone = tone(color, paint.surface.l < 0.5);
    tone.map_or(paint.on_surface, hsla)
}
fn tone(color: Color, dark: bool) -> Option<u32> {
    let (light, on_dark) = match color {
        Color::Black => return None,
        Color::Red => (0xc628_28ff, 0xff6b_60ff),
        Color::Blue => (0x1565_c0ff, 0x4dab_f5ff),
        Color::Green => (0x2e75_32ff, 0x66bb_6aff),
        Color::Yellow => (0x8a5a_00ff, 0xffc1_07ff),
        Color::Grey => (0x6161_61ff, 0xa8a8_a8ff),
    };
    Some(if dark { on_dark } else { light })
}

/// Where a part of a text leads.
#[derive(Clone)]
enum Leads {
    Link(SharedString),
    Person { id: String, name: String },
}
impl Leads {
    fn follow(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Link(address) => open_link(address, window, cx),
            Self::Person { id, name } => open_person(id, name, window, cx),
        }
    }
}

/// A picture that stands in a line like a letter.
enum Picture {
    /// An emoji, by the path of its picture.
    Emoji(String),
    /// Whoever is named behind it.
    Face(Person),
}

/// A run of text laid out in one piece: what it says, how each part looks, and where it leads.
#[derive(Default)]
struct Laid<'a> {
    /// Whoever is known by an id: a name in a message is what they are called now, not what was typed.
    people: &'a [Person],
    text: String,
    styles: Vec<(Range<usize>, HighlightStyle)>,
    code: Vec<Range<usize>>,
    links: Vec<(Range<usize>, Leads)>,
    /// The parts that lie on a ground of their own, with its color and how far it reaches beside the letters.
    grounds: Vec<(Range<usize>, Hsla, f32)>,
    /// Where a picture stands in the text.
    pictures: Vec<(usize, Picture)>,
}
/// The room in a line that an emoji's picture is drawn over, 1.35 times as wide as the letters are high.
const ROOM: &str = "\u{2003}\u{2005}\u{200a}";
/// The room of a face before a name: 16 pixels where the letters have 14.
const FACE_ROOM: &str = "\u{2003}\u{2006}";
const FACE: f32 = 16.;

impl Laid<'_> {
    fn push(&mut self, words: &str, style: HighlightStyle) -> Range<usize> {
        let start = self.text.len();
        self.text.push_str(words);
        let place = start..self.text.len();
        if !words.is_empty() {
            self.styles.push((place.clone(), style));
        }
        place
    }

    fn add(&mut self, nodes: &[Inline], style: HighlightStyle, me: &str, cx: &App) {
        let paint = cx.paint();
        let named = HighlightStyle {
            color: Some(paint.primary),
            // Chinese letters have no weight of their own between the usual one and this.
            font_weight: Some(FontWeight::SEMIBOLD),
            ..style
        };
        for node in nodes {
            match node {
                Inline::Text(words) => {
                    let mut from = 0;
                    for (place, path) in stickers::within(words) {
                        self.push(&words[from..place.start], style);
                        let room = self.push(ROOM, style);
                        self.pictures.push((room.start, Picture::Emoji(path)));
                        from = place.end;
                    }
                    self.push(&words[from..], style);
                }
                Inline::Code(words) => {
                    let place = self.push(words, style);
                    self.grounds
                        .push((place.clone(), paint.surface_container, 3.));
                    self.code.push(place);
                }
                Inline::Link { href, text } => {
                    let style = HighlightStyle {
                        color: Some(paint.primary),
                        underline: Some(UnderlineStyle {
                            thickness: px(1.),
                            ..Default::default()
                        }),
                        ..style
                    };
                    let place = self.push(text, style);
                    self.links.push((place, Leads::Link(href.clone().into())));
                }
                Inline::Mention { kind, id, text } if kind == "person" => {
                    let known = self.people.iter().find(|person| person.id == *id);
                    let mut person = known.cloned().unwrap_or_else(|| Person {
                        id: id.clone(),
                        name: text.strip_prefix('@').unwrap_or(text).to_owned(),
                        ..Default::default()
                    });
                    if person.state.as_deref() == Some("erased") {
                        person.name = cx.text("chat.deletedUser").to_string();
                    }
                    let room = self.push(FACE_ROOM, named);
                    let name = self.push(&format!("@{}", person.name), named);
                    let place = room.start..name.end;
                    if id == me {
                        let ground = (place.clone(), paint.secondary_container, 2.);
                        self.grounds.push(ground);
                    }
                    let (id, name) = (id.clone(), person.name.clone());
                    self.links.push((place, Leads::Person { id, name }));
                    self.pictures.push((room.start, Picture::Face(person)));
                }
                Inline::Mention { text, .. } => _ = self.push(text, named),
                Inline::Everyone => _ = self.push(EVERYONE, named),
                Inline::Marked(mark, children) => {
                    let mut style = style;
                    match mark {
                        Mark::Bold => style.font_weight = Some(FontWeight::BOLD),
                        Mark::Italic => style.font_style = Some(FontStyle::Italic),
                        Mark::Strike => {
                            style.strikethrough = Some(StrikethroughStyle {
                                thickness: px(1.),
                                ..Default::default()
                            });
                        }
                        Mark::Underline => {
                            style.underline = Some(UnderlineStyle {
                                thickness: px(1.),
                                ..Default::default()
                            });
                        }
                        Mark::Color(color) => style.color = Some(shade(*color, cx)),
                        Mark::Code => {}
                    }
                    self.add(children, style, me, cx);
                }
            }
        }
    }

    fn words(self, id: impl Into<SharedString>, cx: &App) -> Words {
        let id = ElementId::Name(id.into());
        let text = SharedString::from(self.text);
        let family = cx.theme().mono_font_family.clone();
        let code = self.code.into_iter().map(|place| (place, family.clone()));
        Words {
            id,
            styled: StyledText::new(text.clone())
                .with_highlights(self.styles)
                .with_font_family_overrides(code.collect::<Vec<_>>()),
            text,
            links: self.links.into(),
            grounds: self.grounds,
            pictures: self.pictures,
            drawn: vec![],
        }
    }
}

/// The blocks of a message, one under the other, by the measures of the page (`modules/chat/client/chat.css`). `id`
/// tells one message's text from another's, and `people` are those whose names are known here.
pub fn blocks(id: &str, blocks: &[Block], people: &[Person], window: &Window, cx: &App) -> Div {
    let paint = cx.paint();
    let whole = column().min_w_0().line_height(px(20.));
    if let Some(rows) = text::table(blocks) {
        let height = window.viewport_size().height * 0.42;
        return whole.child(table(id, &rows, height, cx));
    }
    let me = &Workspace::of(cx).me.user.id;
    let line = |at: String, nodes: &[Inline]| {
        let mut laid = Laid {
            people,
            ..Default::default()
        };
        laid.add(nodes, HighlightStyle::default(), me, cx);
        laid.words(format!("{id} {at}"), cx)
    };
    let mut before = None;
    whole.children(blocks.iter().enumerate().map(|(at, block)| {
        let last = before.replace(block);
        let follows = matches!(last, Some(Block::Paragraph(_)));
        // What stands on a ground or behind a bar of its own keeps the same distance above and below.
        let set_off = |block: &Block| matches!(block, Block::Quote(_) | Block::Code(_));
        let both = matches!((last, block), (Some(Block::Quote(_)), Block::Quote(_)));
        let apart = last.is_some_and(|last| !both && (set_off(last) || set_off(block)));
        let drawn = match block {
            Block::Paragraph(nodes) => div()
                .min_w_0()
                .when(follows, |words| words.mt(px(4.)))
                .child(line(at.to_string(), nodes)),
            // The lines of a quote have no space between them, so that their bars are one.
            Block::Quote(nodes) => div()
                .min_w_0()
                .pl(px(10.))
                .border_l_3()
                .border_color(paint.outline)
                .child(line(at.to_string(), nodes)),
            Block::Code(code) => {
                let mut laid = Laid::default();
                let place = laid.push(code, HighlightStyle::default());
                laid.code.push(place);
                let words = laid.words(format!("{id} {at}"), cx);
                // A line of code is never broken: a long one is scrolled.
                let scrolled = div()
                    .id(SharedString::from(format!("{id} {at} code")))
                    .max_w_full()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(paint.surface_container)
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .whitespace_nowrap()
                    .text_size(px(13.))
                    .child(div().flex().child(div().flex_none().child(words)));
                div().flex().min_w_0().child(scrolled)
            }
            Block::List { ordered, items } => {
                let items = items.iter().enumerate().map(|(number, nodes)| {
                    let sign = if *ordered {
                        format!("{}.", number + 1)
                    } else {
                        "\u{2022}".to_owned()
                    };
                    let sign = div()
                        .w(px(24.))
                        .pr(px(6.))
                        .flex_none()
                        .text_right()
                        .whitespace_nowrap()
                        .child(sign);
                    row().items_start().child(sign).child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(line(format!("{at}.{number}"), nodes)),
                    )
                });
                column().mt(px(4.)).children(items.collect::<Vec<_>>())
            }
        };
        drawn.when(apart, |block| block.mt(px(8.)))
    }))
}

/// Cells that were copied from a sheet. They are laid out by columns, each as wide as its widest cell, and all rows
/// have one height, so that they stand in line without being measured.
fn table(id: &str, rows: &[Vec<&str>], height: Pixels, cx: &App) -> impl IntoElement + use<> {
    let paint = cx.paint();
    let columns = rows.first().map_or(0, Vec::len);
    let columns = (0..columns).map(|column_at| {
        let cells = rows.iter().enumerate().map(|(at, row)| {
            let mut laid = Laid::default();
            laid.push(row[column_at], HighlightStyle::default());
            div()
                .h(px(33.))
                .px(px(10.))
                .py(px(6.))
                .border_t_1()
                .border_color(paint.outline_variant)
                .when(at % 2 == 1, |cell| cell.bg(paint.state_hover))
                .child(laid.words(format!("{id} {at}:{column_at}"), cx))
        });
        column()
            .flex_none()
            .border_l_1()
            .border_color(paint.outline_variant)
            .children(cells)
    });
    // Digits of one width stand under each other.
    let digits = FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]));
    let cells = row()
        .flex_none()
        .border_r_1()
        .border_b_1()
        .border_color(paint.outline_variant)
        .font_features(digits)
        .whitespace_nowrap()
        .children(columns.collect::<Vec<_>>());
    div()
        .id(SharedString::from(format!("{id} table")))
        .relative()
        .max_w_full()
        .max_h(height)
        .overflow_scroll()
        .restrict_scroll_to_axis()
        .child(div().flex().child(cells))
        .named("table")
}

/// Text that is selected with what stands around it, and whose links open.
pub struct Words {
    id: ElementId,
    text: SharedString,
    styled: StyledText,
    links: Rc<[(Range<usize>, Leads)]>,
    grounds: Vec<(Range<usize>, Hsla, f32)>,
    pictures: Vec<(usize, Picture)>,
    drawn: Vec<AnyElement>,
}

/// What stays between two frames.
#[derive(Clone)]
pub struct Kept {
    selection: TextSelectionHandle,
    /// The link the mouse went down on, and whether it is over one.
    pressed: Rc<Cell<Option<usize>>>,
    over: Rc<Cell<bool>>,
    _refresh: Rc<Subscription>,
}

impl Element for Words {
    type RequestLayoutState = Kept;
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Kept) {
        let global = global.expect("an element with an id has a global one");
        let kept = window.with_element_state(global, |kept: Option<Kept>, window| {
            let kept = kept.unwrap_or_else(|| {
                let selection = TextSelectionHandle::new(self.text.clone(), cx);
                let refresh = selection.refresh_window_on_change(window, cx);
                Kept {
                    selection,
                    pressed: Rc::default(),
                    over: Rc::default(),
                    _refresh: Rc::new(refresh),
                }
            });
            (kept.clone(), kept)
        });
        let (layout, ()) = self.styled.request_layout(None, inspector, window, cx);
        (layout, kept)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Kept,
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        self.styled
            .prepaint(None, inspector, bounds, &mut (), window, cx);
        let layout = self.styled.layout().clone();
        let style = window.text_style();
        let emoji = f32::from(style.font_size.to_pixels(window.rem_size())) * 1.35;
        for (at, picture) in &self.pictures {
            let (picture, size) = match picture {
                Picture::Emoji(path) => {
                    let picture = stickers::drawn(path, emoji, window, cx);
                    (picture.map(IntoElement::into_any_element), emoji)
                }
                Picture::Face(person) => {
                    let (name, picture) = (person.name.clone(), person.picture.clone());
                    let face = people::person(&person.id, name, picture, FACE, cx).square();
                    (Some(face.into_any_element()), FACE)
                }
            };
            let place = layout.position_for_index(*at);
            if let (Some(mut place), Some(mut picture)) = (place, picture) {
                place.y += (layout.line_height() - px(size)) / 2.;
                picture.prepaint_as_root(place, AvailableSpace::min_size(), window, cx);
                self.drawn.push(picture);
            }
        }
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        kept: &mut Kept,
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let registration = TextSelectionRegistration::new(hitbox.clone(), bounds)
            .with_text_bounds(vec![bounds])
            .with_rendered_element(&kept.selection, window, cx)
            .in_paint_order();
        kept.selection.register(registration, window, cx);
        let layout = self.styled.layout().clone();
        let run = TextSelectionRun::new(self.text.clone(), layout.clone(), bounds);
        let selected = kept.selection.update_runs(&[run], cx);
        let size = window.text_style().font_size.to_pixels(window.rem_size());
        for (place, color, beside) in &self.grounds {
            for ground in rows_of(&layout, &self.text, place.clone(), size) {
                let ground = ground.extend(Edges {
                    left: px(*beside),
                    right: px(*beside),
                    top: px(-1.),
                    bottom: px(-1.),
                });
                window.paint_quad(fill(ground, *color).corner_radii(px(4.)));
            }
        }
        let color = cx.paint().primary.opacity(0.22);
        for place in selected.ranges().iter().flatten() {
            let ends = (
                layout.position_for_index(place.start),
                layout.position_for_index(place.end),
            );
            if let (Some(start), Some(end)) = ends {
                for lit in lines(start, end, bounds, layout.line_height()) {
                    window.paint_quad(fill(lit, color));
                }
            }
        }
        self.styled
            .paint(None, inspector, bounds, &mut (), &mut (), window, cx);
        for picture in &mut self.drawn {
            picture.paint(window, cx);
        }
        if self.links.is_empty() {
            return;
        }

        let (links, area) = (self.links.clone(), hitbox.clone());
        let link_at = Rc::new(move |position: Point<Pixels>, window: &Window| {
            let at = layout.index_for_position(position).ok()?;
            let found = links.iter().position(|(place, _)| place.contains(&at));
            found.filter(|_| area.is_hovered(window))
        });
        if link_at(window.mouse_position(), window).is_some() {
            window.set_cursor_style(CursorStyle::PointingHand, hitbox);
        }
        window.on_mouse_event({
            let (link_at, over) = (link_at.clone(), kept.over.clone());
            move |event: &MouseMoveEvent, phase, window, _| {
                let now = link_at(event.position, window).is_some();
                if phase == DispatchPhase::Bubble && over.replace(now) != now {
                    window.refresh();
                }
            }
        });
        window.on_mouse_event({
            let (link_at, pressed) = (link_at.clone(), kept.pressed.clone());
            move |event: &MouseDownEvent, phase, window, _| {
                if phase == DispatchPhase::Bubble {
                    pressed.set(link_at(event.position, window));
                }
            }
        });
        window.on_mouse_event({
            let (links, pressed) = (self.links.clone(), kept.pressed.clone());
            move |event: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                // Let go somewhere else, it was a selection.
                let link = pressed
                    .take()
                    .filter(|at| link_at(event.position, window) == Some(*at));
                if let Some(at) = link {
                    links[at].1.follow(window, cx);
                }
            }
        });
    }
}

/// Where a part of a text lies, row by row, without the empty end of a row that was broken in it.
fn rows_of(
    layout: &TextLayout,
    text: &str,
    place: Range<usize>,
    size: Pixels,
) -> Vec<Bounds<Pixels>> {
    let mut rows: Vec<Bounds<Pixels>> = vec![];
    let letters = text[place.clone()].char_indices();
    for (at, letter) in letters.map(|(at, letter)| (place.start + at, letter)) {
        let next = at + letter.len_utf8();
        let (Some(from), Some(to)) = (
            layout.position_for_index(at),
            layout.position_for_index(next),
        ) else {
            continue;
        };
        // The last letter of a row has the next one below it: it is as wide as such a letter is.
        let wide = if letter.is_whitespace() {
            px(0.)
        } else {
            size * if letter.is_ascii() { 0.6 } else { 1. }
        };
        let right = if to.y == from.y { to.x } else { from.x + wide };
        match rows.last_mut().filter(|row| row.top() == from.y) {
            Some(row) => row.size.width = right - row.left(),
            None => rows.push(Bounds::from_corners(
                from,
                Point::new(right, from.y + layout.line_height()),
            )),
        }
    }
    rows
}

/// The ground of a selection from one place to another, line by line.
fn lines(
    start: Point<Pixels>,
    end: Point<Pixels>,
    bounds: Bounds<Pixels>,
    line: Pixels,
) -> Vec<Bounds<Pixels>> {
    let corner = |x, y| Point::new(x, y);
    if start.y == end.y {
        return vec![Bounds::from_corners(start, corner(end.x, end.y + line))];
    }
    let mut out = vec![Bounds::from_corners(
        start,
        corner(bounds.right(), start.y + line),
    )];
    if end.y > start.y + line {
        out.push(Bounds::from_corners(
            corner(bounds.left(), start.y + line),
            corner(bounds.right(), end.y),
        ));
    }
    out.push(Bounds::from_corners(
        corner(bounds.left(), end.y),
        corner(end.x, end.y + line),
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::{Color, tone};
    use ows_ui::look::hsla;

    /// What WCAG calls the contrast of two colors.
    fn contrast(one: u32, other: u32) -> f32 {
        let light = |color: u32| {
            let color = hsla(color).to_rgb();
            let part = |part: f32| {
                if part <= 0.04045 {
                    part / 12.92
                } else {
                    ((part + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(color.r) + 0.7152 * part(color.g) + 0.0722 * part(color.b)
        };
        let (one, other) = (light(one), light(other));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    #[test]
    fn colored_words_can_be_read_on_every_ground() {
        // The content's ground, and the darkest or lightest band under the mouse.
        let grounds = [
            (false, [0xffff_ffff, 0xf0f0_f0ff]),
            (true, [0x1a1d_21ff, 0x2b2d_31ff]),
        ];
        for color in [
            Color::Red,
            Color::Blue,
            Color::Green,
            Color::Yellow,
            Color::Grey,
        ] {
            for (dark, grounds) in grounds {
                for ground in grounds {
                    let seen = contrast(tone(color, dark).unwrap(), ground);
                    assert!(seen >= 4.5, "{color:?} on {ground:08x} has {seen:.2}");
                }
            }
        }
    }
}
