//! The sites a person has: which ones the side shows, the way to start one, the list, and the chosen one beside it.

use crate::{
    Sites, copy_link, cover, place,
    start::{GAP, Grid, high},
};
use gpui::{
    AnyElement, App, Context, Div, Entity, FontWeight, KeyDownEvent, ObjectFit, Pixels, Role,
    SharedString, Size, Stateful, Window, canvas, div, prelude::*, px, size,
};
use gpui_component::{
    button::ButtonVariants,
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement,
    tooltip::Tooltip,
    v_virtual_list,
};
use ows_api::sites::project_list::Project as Site;
use ows_ui::{
    Loaded, Named, Paints, Route, When, Words, Workspace, beside,
    cards::{Tone, state},
    parts::{
        column, empty, failed, heading, icon_button, lifted, main_head, menu_item, quiet, row,
        side, side_head, side_row, side_section, small_button, symbol, waiting_rows,
    },
    picture::picture,
    pieces::{finder, segment, segments},
    workspace::open_in_browser,
};
use std::{ops::Range, rc::Rc};

const VIEWS: [(&str, &str); 3] = [("all", "web"), ("mine", "edit"), ("visible", "visibility")];
const STATES: [(&str, &str); 2] = [("published", "public"), ("draft", "draft")];
/// The space beside what the page holds.
pub const EDGE: f32 = 16.;
/// The height of a line, and of what a card says under its picture: only those that are seen are drawn.
const LINE: f32 = 64.;
const FOOT: f32 = 68.;
const TITLE: f32 = 40.;
/// Under which name the client keeps whether sites stand in lines.
pub const IN_LINES: &str = "sites in lines";

/// What stands under each other on the first page.
enum Row {
    Start,
    Title,
    Cards(Range<usize>),
    Line(usize),
}

fn belongs(site: &Site, view: &str) -> bool {
    match view {
        "mine" => site.access.can_edit,
        "visible" => !site.access.can_edit,
        "published" => site.published.is_some(),
        "draft" => site.published.is_none(),
        _ => true,
    }
}
fn has_words(site: &Site, words: &str) -> bool {
    let address = site.address.as_deref().unwrap_or_default();
    site.name.to_lowercase().contains(words) || address.contains(words)
}

impl Sites {
    pub(crate) fn draw_home(&self, cx: &mut Context<Self>) -> AnyElement {
        let title = cx.text(&format!("sites.view.{}", self.view));
        let make = small_button("make")
            .primary()
            .icon(symbol("add").size(px(16.)))
            .label(cx.text("sites.create"))
            .on_click(cx.listener(|this, _, window, cx| this.make_blank(window, cx)))
            .named("make");
        // The assistant builds a site with the person, where the workspace has one.
        let helps = beside::all(cx).iter().any(|one| one.id == "copilot");
        let build = helps.then(|| {
            small_button("build")
                .icon(symbol("wand_stars").size(px(16.)))
                .label(cx.text("sites.buildWithAi"))
                .on_click(|_, window, cx| {
                    let prompt = cx.text("sites.buildPrompt");
                    let route = Route::of(["copilot"]).with("prompt", prompt.as_ref());
                    beside::ask(route, window, cx);
                })
                .named("build")
        });
        let head = main_head(cx)
            .child(div().flex_1().min_w_0().child(heading(title)))
            .child(place("search", finder(&self.search, cx)))
            .child(self.draw_layouts(cx))
            .children(build)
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
            .children(self.detail.clone())
            .into_any_element()
    }

    /// Whether sites stand as cards or in lines.
    fn draw_layouts(&self, cx: &mut Context<Self>) -> Div {
        let layouts = [
            ("cards", "grid_view", "sites.layoutCards", false),
            ("lines", "view_list", "sites.layoutLines", true),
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
            .child(side_head(cx.text("sites.name"), div()))
            .children(VIEWS.map(|view| self.draw_view(view, cx)))
            .child(side_section(cx.text("sites.states")))
            .children(STATES.map(|view| self.draw_view(view, cx)))
    }

    fn draw_view(&self, (view, icon): (&'static str, &str), cx: &mut Context<Self>) -> AnyElement {
        side_row(view, self.view == view, cx)
            .child(symbol(icon).size(px(18.)))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .child(ows_ui::cut::cut(cx.text(&format!("sites.view.{view}")))),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.view = view;
                // The details beside the list are those of a site in it.
                let open = this
                    .detail
                    .as_ref()
                    .map(|open| open.read(cx).site().to_owned());
                let mut sites = this.sites.ready().into_iter().flatten();
                if open.is_some_and(|open| !sites.any(|one| one.id == open && belongs(one, view))) {
                    this.detail = None;
                }
                cx.notify();
            }))
            .named(format!("view {view}"))
            .into_any_element()
    }

    fn draw_page(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let words = self.search.read(cx).value().trim().to_lowercase();
        let starts = self.view == "all" && words.is_empty();
        if starts && self.whole_gallery {
            return self.draw_gallery(width, cx);
        }
        let shown = |site: &&Site| belongs(site, self.view) && has_words(site, &words);
        let sites = self.sites.ready().into_iter().flatten();
        let sites: Vec<_> = sites.filter(shown).cloned().collect();
        let state = match &self.sites {
            Loaded::Waiting => Some(waiting_rows(6).into_any_element()),
            Loaded::Failed(error) => {
                let retry = cx.listener(|this, _, _, cx| {
                    this.sites = Loaded::Waiting;
                    this.read(cx);
                    cx.notify();
                });
                Some(failed(error, retry, cx).into_any_element())
            }
            Loaded::Ready(_) if sites.is_empty() => {
                let (title, lead) = if words.is_empty() {
                    ("sites.none", "sites.noneLead")
                } else {
                    ("sites.noneFound", "sites.noneFoundLead")
                };
                let empty = empty("web", cx.text(title), Some(cx.text(lead)), cx);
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
        let rows = self.rows(sites.len(), starts, grid.cards);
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
            "sites",
            heights,
            move |this, range, window, cx| {
                range
                    .map(|at| match &rows[at] {
                        Row::Start => this.draw_start(width, cx).into_any_element(),
                        Row::Title => row()
                            .h(px(TITLE))
                            .font_weight(FontWeight::BOLD)
                            .child(cx.text("sites.recent"))
                            .into_any_element(),
                        Row::Cards(shown) => {
                            let cards: Vec<_> = sites[shown.clone()]
                                .iter()
                                .map(|site| this.draw_card(site, grid.card, window, cx))
                                .collect();
                            row()
                                .w_full()
                                .items_start()
                                .gap(px(GAP))
                                .children(cards)
                                .into_any_element()
                        }
                        Row::Line(at) => {
                            let ends = (*at == 0, at + 1 == sites.len());
                            this.draw_line(&sites[*at], ends, window, cx)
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
            .id("sites")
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

    fn rows(&self, sites: usize, starts: bool, many: usize) -> Vec<Row> {
        let mut rows = vec![];
        if starts {
            rows.extend([Row::Start, Row::Title]);
        }
        if self.in_lines {
            rows.extend((0..sites).map(Row::Line));
        } else {
            let shown = |at: usize| Row::Cards(at..(at + many).min(sites));
            rows.extend((0..sites).step_by(many).map(shown));
        }
        rows
    }

    fn is_chosen(&self, site: &Site, cx: &App) -> bool {
        let detail = self.detail.as_ref();
        detail.is_some_and(|detail| detail.read(cx).site() == site.id)
    }

    /// What every site does wherever it stands: one click shows what there is to know of it, and a second opens it.
    fn active(&self, stands: Stateful<Div>, site: &Site, cx: &mut Context<Self>) -> AnyElement {
        let (this, context_of, opened) = (cx.entity(), site.clone(), site.clone());
        stands
            .role(Role::Button)
            .aria_label(site.name.clone())
            .aria_selected(self.is_chosen(site, cx))
            .tab_index(0)
            .relative()
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    if event.click_count() > 1 {
                        ows_ui::open(place_of(&opened), window, cx);
                    } else {
                        this.select(&opened.id, window, cx);
                    }
                }),
            )
            .context_menu(move |menu, _, cx| menu_of_site(menu, &this, &context_of, cx))
            .named(format!("site {}", site.name))
            .into_any_element()
    }

    fn draw_more(&self, site: &Site, cx: &mut Context<Self>) -> Div {
        let (this, menu_of) = (cx.entity(), site.clone());
        let more = div().named(format!("more {}", site.name)).child(
            icon_button("more", "more_vert", cx.text("sites.more"))
                .dropdown_menu(move |menu, _, cx| menu_of_site(menu, &this, &menu_of, cx)),
        );
        // The menu is its own: a click on it does not choose the site behind it.
        div().flex_none().occlude().child(more)
    }

    fn draw_card(
        &self,
        site: &Site,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let paint = cx.paint();
        let chosen = self.is_chosen(site, cx);
        let version = site.updated_at.unwrap_or_default() as i64;
        let sheet = match picture(&cover_of(&site.id, version), window, cx) {
            Some(picture) => div().size_full().child(
                picture
                    .w(px(width - 2.))
                    .h(px(high(width) - 2.))
                    .rounded_t(px(7.))
                    .object_fit(ObjectFit::Fill),
            ),
            None => cover::drawn(&site.id, &site.name, width - 2.),
        };
        let card = column()
            .id(SharedString::from(site.id.clone()))
            .flex_none()
            .w(px(width))
            .h(px(high(width) + FOOT))
            .rounded(px(8.))
            .border_1()
            .border_color(if chosen {
                paint.primary
            } else {
                paint.card_outline
            })
            .map(|card| {
                if chosen {
                    card.bg(paint.primary_container)
                        .text_color(paint.on_primary_container)
                } else {
                    card.bg(paint.card)
                        .hover(|card| card.bg(paint.card_hover).shadow(lifted()))
                }
            })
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
                    .pl(px(16.))
                    .pr(px(8.))
                    .gap(px(8.))
                    .child(self.draw_name(site, cx))
                    .child(self.draw_more(site, cx)),
            );
        self.active(card, site, cx)
    }

    /// The name, and under it whether the site is out and where: `/s/team` alone would say little.
    fn draw_name(&self, site: &Site, cx: &App) -> Div {
        let (text, tone) = if site.published.is_some() {
            ("sites.published", Tone::Good)
        } else {
            ("sites.draft", Tone::Plain)
        };
        let address = match &site.address {
            Some(address) => format!("/s/{address}").into(),
            None => cx.text("sites.noAddress"),
        };
        column()
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(ows_ui::cut::cut(site.name.clone())),
            )
            .child(
                row()
                    .gap(px(8.))
                    .child(state(cx.text(text), tone, cx).flex_none())
                    .child(quiet(address, cx).flex_1().min_w_0().truncate()),
            )
    }

    /// The lines are one card together: the first and the last have its corners.
    fn draw_line(
        &self,
        site: &Site,
        (first, last): (bool, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let paint = cx.paint();
        let chosen = self.is_chosen(site, cx);
        let version = site.updated_at.unwrap_or_default() as i64;
        let sheet = match picture(&cover_of(&site.id, version), window, cx) {
            Some(picture) => div().size_full().child(
                picture
                    .size_full()
                    .rounded(px(3.))
                    .object_fit(ObjectFit::Cover),
            ),
            None => cover::drawn(&site.id, "", 60.),
        };
        let sheet = div()
            .flex_none()
            .w(px(60.))
            .h(px(44.))
            .overflow_hidden()
            .rounded(px(4.))
            .border_1()
            .border_color(paint.card_outline)
            .child(sheet);
        let changed = site
            .updated_at
            .map(|at| cx.clock().short(at as i64))
            .unwrap_or_default();
        let line = row()
            .id(SharedString::from(site.id.clone()))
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
            .when(!chosen, |line| line.hover(|line| line.bg(paint.card_hover)))
            .when(chosen, |line| {
                line.bg(paint.primary_container)
                    .text_color(paint.on_primary_container)
            })
            .focus_visible(|line| line.bg(paint.state_hover))
            .child(sheet)
            .child(self.draw_name(site, cx))
            .child(div().flex_none().w(px(92.)).child(quiet(changed, cx)))
            .child(self.draw_more(site, cx));
        self.active(line, site, cx)
    }
}

/// The picture the workspace makes of a site as its draft stood then.
pub fn cover_of(site: &str, version: i64) -> String {
    let site = ows_ui::route::encode(site);
    format!("/workspace-api/files/{site}/cover?v={version}")
}

/// Where the site is opened: its editor for those who may edit it, and the published site for everyone else.
pub fn place_of(site: &Site) -> Route {
    if site.access.can_edit {
        Route::of(["file", &site.id])
    } else {
        Route::of(["sites", "view", &site.id])
    }
}

/// What can be done with a site, by what the person may do.
fn menu_of_site(menu: PopupMenu, sites: &Entity<Sites>, site: &Site, cx: &mut App) -> PopupMenu {
    let act = |item: PopupMenuItem,
               act: fn(&mut Sites, &Site, &mut Window, &mut Context<Sites>)| {
        let (sites, site) = (sites.clone(), site.clone());
        item.on_click(move |_, window, cx| {
            sites.update(cx, |sites, cx| act(sites, &site, window, cx));
        })
    };
    let to = |item: PopupMenuItem, route: Route| {
        item.on_click(move |_, window, cx| ows_ui::open(route.clone(), window, cx))
    };
    let mut menu = menu;
    if site.access.can_edit {
        menu = menu.item(to(
            menu_item("edit-site", "edit", cx.text("sites.edit")),
            Route::of(["file", &site.id]),
        ));
        if site.version > 0 {
            menu = menu.item(to(
                menu_item("preview-site", "visibility", cx.text("sites.preview")),
                preview_of(&site.id, site.version),
            ));
        }
    }
    if site.published.is_some() {
        menu = menu.item(to(
            menu_item("view-site", "web", cx.text("sites.viewPublished")),
            Route::of(["sites", "view", &site.id]),
        ));
        if let Some(address) = site.address.clone() {
            menu = menu.item(
                menu_item("copy-link", "link", cx.text("sites.copyLink"))
                    .on_click(move |_, window, cx| copy_link(&address, window, cx)),
            );
        }
    }
    let route = place_of(site);
    menu = menu.item(
        menu_item("open-browser", "open_in_new", cx.text("sites.browser"))
            .on_click(move |_, _, cx| open_in_browser(&route, cx)),
    );
    if site.access.can_edit {
        menu = menu.separator().item(act(
            menu_item("rename-site", "edit_note", cx.text("sites.rename")),
            Sites::rename,
        ));
    }
    if site.access.can_manage {
        menu = menu.item(act(
            menu_item("trash-site", "delete", cx.text("sites.trash")),
            Sites::trash,
        ));
    }
    menu
}

pub fn preview_of(site: &str, version: i64) -> Route {
    Route::of(["sites", "preview", site, &version.to_string()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_shows_what_belongs_there() {
        let mut site = Site {
            id: "s1".into(),
            name: "Team home".into(),
            address: Some("team".into()),
            ..Default::default()
        };
        assert!(belongs(&site, "visible") && belongs(&site, "draft") && !belongs(&site, "mine"));
        assert_eq!(place_of(&site).to_string(), "#/sites/view/s1");
        site.access.can_edit = true;
        assert!(belongs(&site, "mine") && !belongs(&site, "published"));
        assert_eq!(place_of(&site).to_string(), "#/file/s1");
        assert!(has_words(&site, "team h") && !has_words(&site, "shop"));
        assert_eq!(preview_of("s1", 4).to_string(), "#/sites/preview/s1/4");
    }
}
