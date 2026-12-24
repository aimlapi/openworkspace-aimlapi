//! What narrows a search: the app something is in, when it changed, the part of a document, and who had to do with it.

use super::{DATES, FIELDS, Search};
use gpui::{AnyElement, App, Context, IntoElement, SharedString, div, prelude::*, px};
use gpui_component::{
    Icon,
    button::{Button, ButtonVariants},
    menu::DropdownMenu,
};
use ows_ui::{
    Named, Paints, Route, Words,
    fields::{Offer, select},
    open,
    parts::{card, column, field, glyph, menu_item, row, small_button, symbol},
    passage::{Passage, Resource, source_icon},
    pieces::{app_color, ink_of},
};

/// The apps that stand beside each other, as on the page. The others are behind "More".
const FIRST: [&str; 6] = ["drive", "calendar", "chat", "mail", "todos", "contacts"];

/// The colors of the apps are told by their own names, and three modules belong to one.
fn app(module: &str) -> &str {
    match module {
        "automation" => "flows",
        "minutes" | "transcription" => "meet",
        "todos" => "tasks",
        module => module,
    }
}
pub(super) fn mark(module: &str, size: f32, cx: &App) -> Icon {
    symbol(source_icon(module))
        .size(px(size))
        .flex_none()
        .text_color(ink_of(app_color(app(module)), cx))
}
/// What a kind of resource is called.
pub(super) fn named(kind: &str, cx: &App) -> SharedString {
    let passage = Passage {
        resource: Resource {
            kind: kind.to_owned(),
            ..Default::default()
        },
        ..Default::default()
    };
    passage.source(cx)
}

/// A filter as a pill that fills when it is chosen, like [`ows_ui::pieces::filter`], as a button: it can have an icon
/// and open a menu.
fn pill(id: impl Into<SharedString>, on: bool, cx: &App) -> Button {
    let paint = cx.paint();
    small_button(id.into())
        .rounded(px(14.))
        .px(px(12.))
        .map(|pill| {
            if on {
                pill.bg(paint.primary_container)
                    .text_color(paint.on_primary_container)
                    .border_color(paint.primary_container)
            } else {
                pill.border_color(paint.soft_line())
            }
        })
}

impl Search {
    fn choose_source(&mut self, kind: &str, cx: &mut Context<Self>) {
        // The chosen one again takes the choice back.
        let chosen = if self.filters.source == kind {
            String::new()
        } else {
            kind.to_owned()
        };
        self.alter(|filters| filters.source = chosen, cx);
    }

    pub(super) fn draw_sources(&self, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.filters.source.as_str();
        let one = |kind: &str, icon: Icon, text: SharedString, cx: &mut Context<Self>| {
            let name = if kind.is_empty() { "all" } else { kind };
            let kind = kind.to_owned();
            pill(format!("source {name}"), chosen == kind, cx)
                .icon(icon)
                .label(text)
                .on_click(cx.listener(move |this, _, _, cx| this.choose_source(&kind, cx)))
                .named(format!("source {name}"))
                .into_any_element()
        };
        let all = cx.text("knowledge.search.allSources");
        let mut pills = vec![one("", symbol("apps").size(px(16.)), all, cx)];
        let is_first = |module: &str| FIRST.contains(&module);
        for first in FIRST {
            for (kind, module) in self.sources.iter().filter(|(_, module)| module == first) {
                pills.push(one(kind, mark(module, 16., cx), named(kind, cx), cx));
            }
        }
        let more: Vec<_> = self
            .sources
            .iter()
            .filter(|(_, module)| !is_first(module))
            .cloned()
            .collect();
        if !more.is_empty() {
            let shown = more.iter().find(|(kind, _)| kind == chosen);
            let label = shown.map(|(kind, _)| named(kind, cx));
            let label = label.unwrap_or_else(|| cx.text("knowledge.search.moreApps"));
            let (view, chosen) = (cx.entity(), chosen.to_owned());
            let button = pill("more-sources-of", shown.is_some(), cx)
                .children(shown.map(|(_, module)| mark(module, 16., cx)))
                .child(label)
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, cx| {
                    more.iter().fold(menu, |menu, (kind, module)| {
                        let (view, taken) = (view.clone(), kind.clone());
                        let icon = if *kind == chosen {
                            "check"
                        } else {
                            source_icon(module)
                        };
                        menu.item(
                            menu_item(format!("source {kind}"), icon, named(kind, cx)).on_click(
                                move |_, _, cx| {
                                    view.update(cx, |this, cx| this.choose_source(&taken, cx));
                                },
                            ),
                        )
                    })
                });
            pills.push(
                div()
                    .relative()
                    .child(button)
                    .named("more-apps")
                    .into_any_element(),
            );
        }
        row()
            .flex_wrap()
            .gap(px(8.))
            .children(pills)
            .into_any_element()
    }

    fn draw_dates(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (view, chosen) = (cx.entity(), self.filters.date.clone());
        let name = |date: &str, cx: &App| cx.text(&format!("knowledge.date.{date}"));
        let button = pill("date", chosen != "any", cx)
            .child(symbol("calendar_month").size(px(16.)))
            .child(name(&chosen, cx))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, cx| {
                DATES.iter().fold(menu, |menu, date| {
                    let view = view.clone();
                    let icon = if *date == chosen { "check" } else { "" };
                    menu.item(
                        menu_item(format!("choose {date}"), icon, name(date, cx)).on_click(
                            move |_, _, cx| {
                                view.update(cx, |this, cx| {
                                    this.alter(|filters| filters.date = (*date).to_owned(), cx);
                                });
                            },
                        ),
                    )
                })
            });
        div().relative().child(button).named("date")
    }

    pub(super) fn draw_filters(&self, cx: &mut Context<Self>) -> AnyElement {
        let custom = self.filters.date == "custom";
        let words = self.line(cx);
        let more = pill("more-filters", self.more_filters, cx)
            .icon(glyph("tune").size(px(16.)))
            .label(cx.text("knowledge.search.advanced"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.more_filters = !this.more_filters;
                cx.notify();
            }))
            .named("more-filters");
        let clear = self.is_filtered(cx).then(|| {
            small_button("clear-filters")
                .ghost()
                .label(cx.text("knowledge.search.clearFilters"))
                .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx)))
                .named("clear-filters")
        });
        let in_files = (!words.is_empty()).then(|| {
            small_button("in-drive")
                .ghost()
                .icon(glyph("hard_drive"))
                .label(cx.text("knowledge.inDrive"))
                .on_click(move |_, window, cx| {
                    open(Route::of(["search"]).with("q", words.as_str()), window, cx);
                })
                .named("in-drive")
        });
        let line = row()
            .flex_wrap()
            .gap(px(8.))
            .child(self.draw_dates(cx))
            .child(more)
            .children(clear)
            .child(div().flex_1())
            .children(in_files);
        // A filter that is set stays in sight, whether the panel is open or not.
        let set = !self.filters.field.is_empty() || !self.person.read(cx).chosen().is_empty();
        let panel = (self.more_filters || custom || set).then(|| self.draw_panel(custom, cx));
        column()
            .gap(px(12.))
            .child(line)
            .children(panel)
            .into_any_element()
    }

    fn draw_panel(&self, custom: bool, cx: &mut Context<Self>) -> AnyElement {
        let text = |part: &str| match part {
            "" => cx.text("knowledge.search.all"),
            part => cx.text(&format!("knowledge.search.fields.{part}")),
        };
        let parts = std::iter::once("").chain(FIELDS);
        let parts: Vec<_> = parts.map(|part| Offer::new(part, text(part))).collect();
        let view = cx.entity();
        let part = select(
            "field",
            &self.filters.field,
            parts,
            false,
            move |part, _, cx| {
                view.update(cx, |this, cx| {
                    this.alter(|filters| filters.field = part, cx);
                });
            },
        );
        let person = div()
            .relative()
            .w(px(260.))
            .child(self.person.clone())
            .named("person");
        let days = custom.then(|| {
            row()
                .items_end()
                .gap(px(8.))
                .child(div().w(px(340.)).child(self.days.draw(cx)))
                .child(
                    small_button("apply-days")
                        .label(cx.text("knowledge.search.run"))
                        .on_click(cx.listener(|this, _, _, cx| this.search(cx)))
                        .named("apply-days"),
                )
        });
        card(cx)
            .p(px(16.))
            .child(
                row()
                    .flex_wrap()
                    .items_start()
                    .gap(px(16.))
                    .child(field(cx.text("knowledge.search.field"), part, cx))
                    .child(field(cx.text("knowledge.search.person"), person, cx))
                    .children(days),
            )
            .into_any_element()
    }
}
