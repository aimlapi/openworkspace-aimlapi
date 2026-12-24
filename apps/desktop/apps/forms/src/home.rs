//! The forms a person has: which ones the side shows, the way to start one, and the list.

use crate::{
    Forms,
    cover::{self, Cover},
    place, place_of,
    start::{GAP, Grid, color, high},
};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, Hsla, KeyDownEvent, ObjectFit, Pixels, Role,
    SharedString, Size, Stateful, Window, canvas, div, prelude::*, px, size,
};
use gpui_component::{
    button::ButtonVariants,
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement,
    tooltip::Tooltip,
    v_virtual_list,
};
use ows_api::forms::form_list::Form;
use ows_ui::{
    Loaded, Named, Paints, Route, When, Words, Workspace,
    cards::{Tone, state},
    look::over,
    parts::{
        chip, column, count, empty, failed, heading, icon_button, lifted, main_head, menu_item,
        quiet, row, side, side_head, side_row, side_section, small_button, symbol, waiting_rows,
    },
    picture::picture,
    pieces::{finder, segment, segments, soft_tile},
    workspace::open_in_browser,
};
use std::{ops::Range, rc::Rc};

/// The views of the side, by what the person may do and by how far the form is.
const ROLES: [(&str, &str); 4] = [
    ("all", "list_alt"),
    ("editor", "edit"),
    ("reader", "inbox"),
    ("respondent", "edit_note"),
];
const STATES: [(&str, &str); 3] = [
    ("draft", "draft"),
    ("published", "public"),
    ("closed", "lock"),
];
/// The space beside what the page holds.
pub const EDGE: f32 = 16.;
/// The height of a line, and of what a card says under its picture: only those that are seen are drawn.
const LINE: f32 = 60.;
const FOOT: f32 = 68.;
const TITLE: f32 = 40.;
/// Under which name the client keeps whether forms stand in lines.
pub const IN_LINES: &str = "forms in lines";

/// What stands under each other on the first page.
enum Row {
    Start,
    Title,
    Cards(Range<usize>),
    Line(usize),
}

fn belongs(form: &Form, view: &str) -> bool {
    match view {
        "all" => true,
        "draft" | "published" | "closed" => form.status == view,
        role => form.role == role,
    }
}
fn has_words(form: &Form, words: &str) -> bool {
    let about = form.description.as_deref().unwrap_or_default();
    form.title.to_lowercase().contains(words) || about.to_lowercase().contains(words)
}

impl Forms {
    fn listed(&self, cx: &App) -> Vec<Form> {
        let words = self.search.read(cx).value().trim().to_lowercase();
        let forms = self.forms.ready().into_iter().flatten();
        forms
            .filter(|form| belongs(form, self.view) && has_words(form, &words))
            .cloned()
            .collect()
    }

    pub(crate) fn draw_home(&self, cx: &mut Context<Self>) -> AnyElement {
        let title = cx.text(&format!("forms.view.{}", self.view));
        let make = small_button("make")
            .primary()
            .icon(symbol("add").size(px(16.)))
            .label(cx.text("forms.create"))
            .on_click(cx.listener(|this, _, window, cx| this.make_blank(window, cx)))
            .named("make");
        let head = main_head(cx)
            .child(div().flex_1().min_w_0().child(heading(title)))
            .child(place("search", finder(&self.search, cx)))
            .child(self.draw_layouts(cx))
            .child(make);
        let view = cx.entity();
        // How many cards stand beside each other is a matter of the width there is.
        let measured = canvas(
            move |bounds, _, cx| {
                view.update(cx, |this, cx| {
                    if (this.width - bounds.size.width).abs() > px(1.) {
                        this.width = bounds.size.width;
                        cx.notify();
                    }
                });
            },
            |_, _, _, _| {},
        );
        let width = f32::from(self.width) - 2. * EDGE;
        row()
            .size_full()
            .items_stretch()
            .child(self.draw_side(cx))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .bg(cx.paint().content)
                    .child(head)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(measured.absolute().size_full())
                            .children((width > 0.).then(|| self.draw_page(width, cx))),
                    ),
            )
            .into_any_element()
    }

    /// Whether forms stand as cards or in lines.
    fn draw_layouts(&self, cx: &mut Context<Self>) -> Div {
        let layouts = [
            ("cards", "grid_view", "forms.layoutCards", false),
            ("lines", "view_list", "forms.layoutLines", true),
        ];
        segments(cx).children(layouts.map(|(name, icon, text, in_lines)| {
            let text = cx.text(text);
            segment(name, "", self.in_lines == in_lines, cx)
                .gap_0()
                .px(px(6.))
                .aria_label(text.clone())
                .child(symbol(icon).size(px(18.)))
                .tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.in_lines = in_lines;
                    Workspace::of(cx).store.choose(IN_LINES, &in_lines);
                    cx.notify();
                }))
                .named(format!("layout {name}"))
        }))
    }

    fn draw_side(&self, cx: &mut Context<Self>) -> Div {
        side(cx)
            .child(side_head(cx.text("forms.name"), div()))
            .children(ROLES.map(|view| self.draw_view(view, cx)))
            .child(side_section(cx.text("forms.states")))
            .children(STATES.map(|view| self.draw_view(view, cx)))
    }

    fn draw_view(&self, (view, icon): (&'static str, &str), cx: &mut Context<Self>) -> AnyElement {
        let open = self.view == view;
        let forms = self.forms.ready().into_iter().flatten();
        // What waits to be filled in is worth a number; the rest is only where it is.
        let waits = match view {
            "respondent" => forms
                .filter(|form| belongs(form, view) && form.status == "published")
                .count(),
            _ => 0,
        };
        side_row(view, open, cx)
            .child(symbol(icon).size(px(18.)))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .child(ows_ui::cut::cut(cx.text(&format!("forms.view.{view}")))),
            )
            .children(count(waits, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.view = view;
                cx.notify();
            }))
            .named(format!("view {view}"))
            .into_any_element()
    }

    fn draw_page(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let searches = !self.search.read(cx).value().trim().is_empty();
        let starts = self.view == "all" && !searches;
        if starts && self.whole_gallery {
            return self.draw_gallery(width, cx);
        }
        let forms = self.listed(cx);
        let state = match &self.forms {
            Loaded::Waiting => Some(waiting_rows(6).into_any_element()),
            Loaded::Failed(error) => {
                let retry = cx.listener(|this, _, _, cx| {
                    this.forms = Loaded::Waiting;
                    this.read(cx);
                    cx.notify();
                });
                Some(failed(error, retry, cx).into_any_element())
            }
            Loaded::Ready(_) if forms.is_empty() => {
                let (title, lead) = if searches {
                    ("forms.noneFound", "forms.noneFoundLead")
                } else {
                    ("forms.none", "forms.noneLead")
                };
                let empty = empty("list_alt", cx.text(title), Some(cx.text(lead)), cx);
                Some(empty.named("empty").into_any_element())
            }
            Loaded::Ready(_) => None,
        };
        if let Some(state) = state {
            let start = starts.then(|| self.draw_start(width, cx));
            return column()
                .size_full()
                .children(start.map(|start| div().flex_none().px(px(EDGE)).child(start)))
                .child(div().flex_1().min_h_0().child(state))
                .into_any_element();
        }
        let grid = Grid::of(width);
        let rows = self.rows(forms.len(), starts, grid.cards);
        let heights: Rc<Vec<Size<Pixels>>> = Rc::new(
            rows.iter()
                .map(|row| {
                    let height = match row {
                        Row::Start => grid.strip(),
                        Row::Title => TITLE,
                        Row::Cards(_) => high(grid.card) + FOOT + GAP,
                        Row::Line(_) => LINE,
                    };
                    size(px(0.), px(height))
                })
                .collect(),
        );
        let list = v_virtual_list(
            cx.entity(),
            "forms",
            heights,
            move |this, range, window, cx| {
                range
                    .map(|at| match &rows[at] {
                        Row::Start => this.draw_start(width, cx).into_any_element(),
                        Row::Title => row()
                            .h(px(TITLE))
                            .font_weight(FontWeight::BOLD)
                            .child(cx.text("forms.recent"))
                            .into_any_element(),
                        Row::Cards(shown) => {
                            let cards: Vec<_> = forms[shown.clone()]
                                .iter()
                                .map(|form| this.draw_card(form, grid.card, window, cx))
                                .collect();
                            row()
                                .w_full()
                                .items_start()
                                .gap(px(GAP))
                                .children(cards)
                                .into_any_element()
                        }
                        Row::Line(at) => {
                            let ends = (*at == 0, at + 1 == forms.len());
                            this.draw_line(&forms[*at], ends, cx)
                        }
                    })
                    .collect::<Vec<_>>()
            },
        )
        .track_scroll(&self.scroll)
        .px(px(EDGE))
        .pt(px(if starts { 0. } else { 16. }))
        .pb(px(24.));
        div()
            .id("forms")
            .size_full()
            .child(list)
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "down" => window.focus_next(cx),
                    "up" => window.focus_prev(cx),
                    _ => return,
                }
                cx.stop_propagation();
            })
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }

    fn rows(&self, forms: usize, starts: bool, many: usize) -> Vec<Row> {
        let mut rows = vec![];
        if starts {
            rows.extend([Row::Start, Row::Title]);
        }
        if self.in_lines {
            rows.extend((0..forms).map(Row::Line));
        } else {
            let shown = |at: usize| Row::Cards(at..(at + many).min(forms));
            rows.extend((0..forms).step_by(many).map(shown));
        }
        rows
    }

    /// What every form does wherever it stands: a click opens it, and its menu is under the other button.
    fn active(&self, stands: Stateful<Div>, form: &Form, cx: &mut Context<Self>) -> AnyElement {
        let (this, context_of, opened) = (cx.entity(), form.clone(), form.clone());
        stands
            .role(Role::Button)
            .aria_label(form.title.clone())
            .tab_index(0)
            .relative()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| this.open(&opened, window, cx)))
            .context_menu(move |menu, _, cx| menu_of_form(menu, &this, &context_of, cx))
            .named(format!("form {}", form.title))
            .into_any_element()
    }

    fn draw_more(&self, form: &Form, cx: &mut Context<Self>) -> Div {
        let (this, menu_of) = (cx.entity(), form.clone());
        let more = div().named(format!("more {}", form.title)).child(
            icon_button("more", "more_vert", cx.text("forms.more"))
                .dropdown_menu(move |menu, _, cx| menu_of_form(menu, &this, &menu_of, cx)),
        );
        // The menu is its own: a click on it does not open the form behind it.
        div().flex_none().occlude().child(more)
    }

    fn draw_card(
        &self,
        form: &Form,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let paint = cx.paint();
        let accent = accent_of(form, cx);
        let id = ows_ui::route::encode(&form.id);
        let path = format!("/workspace-api/files/{id}/cover?v={}", form.updated_at);
        let sheet = match picture(&path, window, cx) {
            Some(picture) => div().size_full().child(
                picture
                    .w(px(width - 2.))
                    .h(px(high(width) - 2.))
                    .rounded_t(px(7.))
                    .object_fit(ObjectFit::Fill),
            ),
            None => Cover {
                title: form.title.clone().into(),
                accent,
                ground: over(accent, 0.12, gpui::white()),
                picture: None,
                asks: vec![],
            }
            .draw(width - 2.),
        };
        let card = column()
            .id(SharedString::from(form.id.clone()))
            .flex_none()
            .w(px(width))
            .h(px(high(width) + FOOT))
            .rounded(px(8.))
            .border_1()
            .border_color(paint.card_outline)
            .bg(paint.card)
            .hover(|card| card.bg(paint.card_hover).shadow(lifted()))
            .focus_visible(|card| card.border_color(paint.focus_ring))
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .h(px(high(width) - 1.))
                    .overflow_hidden()
                    .border_b_1()
                    .border_color(paint.divider_soft)
                    .child(sheet.rounded_t(px(7.))),
            )
            .child(
                row()
                    .flex_1()
                    // The name begins where the sheet of the picture does.
                    .pl(px(cover::EDGE * width / cover::SHEET))
                    .pr(px(8.))
                    .gap(px(8.))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(ows_ui::cut::cut(form.title.clone())),
                            )
                            .child(
                                row()
                                    .gap(px(8.))
                                    .child(state_of(form, cx).flex_none())
                                    .child(
                                        quiet(self.about(form, cx), cx)
                                            .flex_1()
                                            .min_w_0()
                                            .truncate(),
                                    ),
                            ),
                    )
                    .child(self.draw_more(form, cx)),
            );
        self.active(card, form, cx)
    }

    /// How many answered, for those who may read that, and what the person does with the form for the others.
    fn about(&self, form: &Form, cx: &App) -> SharedString {
        match form.response_count {
            Some(count) => cx.text_with("forms.answers", &[("count", count.into())]),
            None => cx.text(&format!("forms.role.{}", form.role)),
        }
    }

    /// The lines are one card together: the first and the last have its corners.
    fn draw_line(
        &self,
        form: &Form,
        (first, last): (bool, bool),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let paint = cx.paint();
        let lead = form.description.clone();
        let lead = lead.filter(|lead| !lead.trim().is_empty());
        let lead = lead.map_or_else(|| cx.text(&format!("forms.role.{}", form.role)), Into::into);
        let answers = form
            .response_count
            .map(|count| cx.text_with("forms.answers", &[("count", count.into())]));
        let fact = |wide: f32| row().flex_none().w(px(wide));
        let line = row()
            .id(SharedString::from(form.id.clone()))
            .h(px(LINE))
            .w_full()
            .pl(px(16.))
            .pr(px(8.))
            .gap(px(12.))
            .bg(paint.card)
            .border_x_1()
            .border_color(paint.card_outline)
            .when(first, |line| line.border_t_1().rounded_t(px(8.)))
            .when(last, |line| line.rounded_b(px(8.)))
            .border_b_1()
            .hover(|line| line.bg(paint.card_hover))
            .focus_visible(|line| line.bg(paint.state_hover))
            .child(soft_tile("list_alt", accent_of(form, cx), 36., cx))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(
                        row()
                            .gap(px(8.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(ows_ui::cut::cut(form.title.clone())),
                            )
                            .children(form.quiz_enabled.then(|| {
                                let words = cx.text("forms.quiz");
                                chip(words, paint.tertiary_container, paint.on_surface).flex_none()
                            })),
                    )
                    .child(quiet(lead, cx).truncate()),
            )
            .child(fact(96.).children(answers.map(|answers| quiet(answers, cx))))
            .child(fact(76.).child(state_of(form, cx)))
            .child(fact(92.).child(quiet(cx.clock().short(form.updated_at), cx)))
            .child(self.draw_more(form, cx));
        self.active(line, form, cx)
    }
}

/// The color its owner gave the form.
fn accent_of(form: &Form, cx: &App) -> Hsla {
    color(form.theme_accent_color.clone()).unwrap_or(cx.paint().primary)
}
fn state_of(form: &Form, cx: &App) -> Div {
    let tone = match form.status.as_str() {
        "published" => Tone::Good,
        _ => Tone::Plain,
    };
    state(cx.text(&format!("forms.status.{}", form.status)), tone, cx)
}

/// What can be done with a form, by what the person may do.
fn menu_of_form(
    menu: PopupMenu,
    forms: &gpui::Entity<Forms>,
    form: &Form,
    cx: &mut App,
) -> PopupMenu {
    let edits = form.role == "editor";
    let act = |item: PopupMenuItem,
               act: fn(&mut Forms, &Form, &mut Window, &mut Context<Forms>)| {
        let (forms, form) = (forms.clone(), form.clone());
        item.on_click(move |_, window, cx| {
            forms.update(cx, |forms, cx| act(forms, &form, window, cx));
        })
    };
    let to = |item: PopupMenuItem, route: Route| {
        item.on_click(move |_, window, cx| ows_ui::open(route.clone(), window, cx))
    };
    let mut fill = Route::of(["forms", &form.id]);
    fill.path.push("respond".into());
    let mut menu = menu.item(
        menu_item(
            "open-form",
            if edits { "edit" } else { "open_in_new" },
            cx.text("forms.open"),
        )
        .on_click({
            let route = place_of(form);
            move |_, window, cx| ows_ui::open(route.clone(), window, cx)
        }),
    );
    if form.role != "respondent" {
        menu = menu.item(to(
            menu_item("fill-form", "edit_note", cx.text("forms.fill")),
            fill,
        ));
    }
    if form.status == "published" {
        menu = menu.item(act(
            menu_item("copy-link", "link", cx.text("forms.copyLink")),
            |forms, form, window, cx| forms.copy_link(form, window, cx),
        ));
    }
    if edits {
        menu = menu
            .separator()
            .item(act(
                menu_item("publish-form", "send", cx.text("forms.publishAndShare")),
                Forms::publish,
            ))
            .item(act(
                menu_item("rename-form", "edit", cx.text("forms.rename")),
                Forms::rename,
            ));
    }
    if let Some(base) = form
        .base_file_id
        .as_ref()
        .filter(|_| form.role != "respondent")
    {
        menu = menu.item(to(
            menu_item("open-table", "dataset", cx.text("forms.table")),
            Route::of(["file", base]),
        ));
    }
    let route = place_of(form);
    menu = menu.item(
        menu_item("open-browser", "public", cx.text("forms.browser"))
            .on_click(move |_, _, cx| open_in_browser(&route, cx)),
    );
    if edits {
        menu = menu.separator().item(act(
            menu_item("delete-form", "delete", cx.text("forms.delete")),
            Forms::delete,
        ));
    }
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_shows_what_belongs_there() {
        let form = Form {
            title: "Lunch orders".into(),
            description: Some("For Friday".into()),
            role: "editor".into(),
            status: "draft".into(),
            ..Default::default()
        };
        let shown = |view| belongs(&form, view);
        assert!(shown("all") && shown("editor") && shown("draft"));
        assert!(!shown("respondent") && !shown("published"));
        assert!(has_words(&form, "friday") && has_words(&form, "lunch") && has_words(&form, ""));
        assert!(!has_words(&form, "dinner"));
    }
}
