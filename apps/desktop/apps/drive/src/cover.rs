//! What a file looks like: the picture the workspace keeps of it, or a small page drawn from the first words of what is
//! written in it.

use gpui::{
    App, Div, FontWeight, Hsla, Img, ObjectFit, SharedString, div, linear_color_stop,
    linear_gradient, prelude::*, px,
};
use ows_ui::{
    Paints,
    look::over,
    parts::{column, row, symbol},
    pieces::{ink_of, tint_of},
};

/// The picture the workspace keeps of a file, over the whole width of its frame. A page is longer than that: it ends
/// over the round corners of the frame, since what overflows is cut off straight. A sheet's cells begin at the edge of
/// the picture, and get the margin that the page of a document has.
///
/// `stands` says that nothing follows under the frame, whose lower corners are round then too.
pub fn kept(sort: &str, picture: Img, stands: bool) -> Div {
    let foot = px(if stands { 7. } else { 0. });
    let frame = div()
        .size_full()
        .rounded_t(px(7.))
        .rounded_b(foot)
        .bg(gpui::white());
    let picture = picture.size_full().object_fit(ObjectFit::Cover);
    let part = || div().size_full().overflow_hidden();
    match sort {
        "sheet" => frame
            .pt(px(14.))
            .px(px(16.))
            .pb(foot)
            .child(part().child(picture)),
        "doc" | "smartdoc" | "pdf" => frame
            .pb(foot)
            .child(part().child(picture.rounded_t(px(7.)))),
        _ => frame.child(picture.rounded_t(px(7.)).rounded_b(foot)),
    }
}

/// The first words of a file as a page of it: a sheet's cells, a deck's title, a document's lines. What has no words
/// shows its kind.
pub fn drawn(
    sort: &str,
    name: &str,
    words: Option<&str>,
    (icon, color): (&'static str, Hsla),
    cx: &App,
) -> Div {
    // A document's tables leave marks of their own between the words.
    let words =
        words.map(|words| words.replace(|one: char| one.is_control() && !"\n\t".contains(one), ""));
    let words = words.as_deref().map(str::trim);
    let words = words.filter(|words| !words.is_empty());
    // A quiet ground: among many files the colors of their kinds would be all one sees.
    let ground = div()
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(cx.paint().surface_container);
    match (sort, words) {
        ("sheet" | "base", Some(words)) => ground.child(cells(words, color, cx)),
        ("slide", words) => ground.child(slide(words.unwrap_or(name), color)),
        ("doc" | "smartdoc" | "pdf", Some(words)) => ground.child(lines(words, cx)),
        _ => ground
            .flex()
            .items_center()
            .justify_center()
            // The same sign stands beside the name: here it only fills the place of a picture.
            .child(
                symbol(icon)
                    .size(px(32.))
                    .text_color(ink_of(color, cx).opacity(0.45)),
            ),
    }
}

/// A sheet of paper, cut off at the foot.
fn paper(cx: &App) -> Div {
    column()
        .absolute()
        .top(px(14.))
        .bottom_0()
        .left(gpui::relative(0.1))
        .right(gpui::relative(0.1))
        .rounded_t(px(4.))
        .overflow_hidden()
        .bg(cx.paint().surface)
        .shadow(ows_ui::parts::resting())
}
fn lines(words: &str, cx: &App) -> Div {
    let paint = cx.paint();
    let mut parts = words.lines().map(str::trim).filter(|line| !line.is_empty());
    let title: SharedString = parts.next().unwrap_or_default().to_owned().into();
    let rest: Vec<SharedString> = parts.take(6).map(|line| line.to_owned().into()).collect();
    paper(cx)
        .px(px(12.))
        .pt(px(10.))
        .gap(px(4.))
        .child(
            div()
                .flex_none()
                .max_h(px(24.))
                .overflow_hidden()
                .text_size(px(9.))
                .line_height(px(12.))
                .font_weight(FontWeight::BOLD)
                .child(title),
        )
        .children(rest.into_iter().map(|line| {
            div()
                .flex_none()
                .max_h(px(33.))
                .overflow_hidden()
                .text_size(px(7.))
                .line_height(px(11.))
                .text_color(paint.on_surface_variant)
                .child(line)
        }))
}
fn cells(words: &str, color: Hsla, cx: &App) -> Div {
    let paint = cx.paint();
    let rows: Vec<Vec<SharedString>> = words
        .lines()
        .take(9)
        .map(|line| {
            let cells = line.split('\t').take(4);
            cells.map(|cell| cell.trim().to_owned().into()).collect()
        })
        .collect();
    let wide = rows.iter().map(Vec::len).max().unwrap_or(1);
    // The line that names the columns is the first that fills them.
    let names = rows
        .iter()
        .position(|cells| cells.len() == wide && cells.iter().all(|cell| !cell.is_empty()));
    let rule = over(paint.outline_variant, 0.7, paint.surface);
    paper(cx).children(rows.into_iter().enumerate().map(|(at, mut cells)| {
        let named = names == Some(at);
        cells.resize(wide, SharedString::default());
        row()
            .flex_none()
            .h(px(14.))
            .border_b_1()
            .border_color(rule)
            .text_size(px(7.))
            .line_height(px(10.))
            .when(named, |row| {
                row.bg(tint_of(color, cx)).font_weight(FontWeight::BOLD)
            })
            .when(!named, |row| row.text_color(paint.on_surface_variant))
            .children(cells.into_iter().enumerate().map(|(at, cell)| {
                div()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .px(px(5.))
                    .pt(px(2.))
                    .truncate()
                    .when(at > 0, |cell| cell.border_l_1().border_color(rule))
                    .child(ows_ui::cut::cut(cell))
            }))
    }))
}
/// The first slide, on a full ground of its color.
fn slide(words: &str, color: Hsla) -> Div {
    let mut parts = words.lines().map(str::trim).filter(|line| !line.is_empty());
    let title: SharedString = parts.next().unwrap_or_default().to_owned().into();
    let under: Option<SharedString> = parts.next().map(|line| line.to_owned().into());
    let deep = over(gpui::black(), 0.45, color);
    column()
        .size_full()
        .justify_center()
        .px(px(18.))
        .gap(px(6.))
        .bg(linear_gradient(
            135.,
            linear_color_stop(deep, 0.),
            linear_color_stop(color, 1.),
        ))
        .text_color(gpui::white())
        .child(
            div()
                .w(px(20.))
                .h(px(3.))
                .rounded_full()
                .bg(gpui::white().opacity(0.8)),
        )
        .child(
            div()
                .max_h(px(36.))
                .overflow_hidden()
                .text_size(px(13.))
                .line_height(px(18.))
                .font_weight(FontWeight::BOLD)
                .child(title),
        )
        .children(under.map(|under| {
            div()
                .truncate()
                .text_size(px(8.))
                .line_height(px(12.))
                .text_color(gpui::white().opacity(0.85))
                .child(ows_ui::cut::cut(under))
        }))
}
