//! Starting a form: from nothing, from a template, from the fields of a table, or from a description.

use crate::{
    Forms,
    cover::{self, Asked, Cover},
};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, Hsla, SharedString, Stateful, Window, div, hsla,
    prelude::*, px, rgb,
};
use gpui_component::{button::ButtonVariants, scroll::ScrollableElement};
use ows_api::forms::{
    FormCreate, FormCreateInput, TemplatesList, TemplatesListInput, TemplatesListOutput,
};
use ows_ui::{
    Calls, Named, Paints, Route, Words,
    parts::{column, lifted, quiet, row, small_button, symbol, toast_problem},
};
use serde_json::Value;

/// The space between what stands beside each other.
pub const GAP: f32 = 16.;
/// The least room a template needs, and a card of a form, and the most that is good for a card.
const TILE: f32 = 140.;
const CARD: f32 = 226.;
const WIDEST: f32 = 360.;

/// How the page is divided. Each card takes the room of two templates, so that both stand on the same lines. Where that
/// would be too much for one, as many cards as fit share the width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub tiles: usize,
    pub tile: f32,
    pub cards: usize,
    pub card: f32,
}
impl Grid {
    pub fn of(width: f32) -> Self {
        let fit = |least: f32| (((width + GAP) / (least + GAP)) as usize).max(1);
        // Half pixels are what a screen can draw: the last one ends where the last one of the other line does.
        let wide =
            |many: usize| ((width - GAP * (many - 1) as f32) * 2. / many as f32).floor() / 2.;
        let tiles = fit(TILE).clamp(2, 8);
        let tile = wide(tiles);
        let pair = tile * 2. + GAP;
        let (cards, card) = if tiles.is_multiple_of(2) && pair <= WIDEST {
            (tiles / 2, pair)
        } else {
            let cards = fit(CARD);
            (cards, wide(cards))
        };
        Self {
            tiles,
            tile,
            cards,
            card,
        }
    }
    /// The height of the strip over the forms.
    pub fn strip(&self) -> f32 {
        16. + 28. + 12. + high(self.tile) + 46. + 12.
    }
}
/// How high a frame of this width is. All pictures are four to three and are shown whole, inside a line of one pixel.
pub fn high(width: f32) -> f32 {
    (width - 2.) * 0.75 + 2.
}
/// Templates one beside the other, and the next ones under them.
fn lines(tiles: usize, mut cards: Vec<AnyElement>) -> Div {
    let mut lines = column().gap(px(GAP));
    while !cards.is_empty() {
        let rest = cards.split_off(tiles.min(cards.len()));
        lines = lines.child(row().items_start().gap(px(GAP)).children(cards));
        cards = rest;
    }
    lines
}

/// What the gallery shows of a template.
pub struct Template {
    pub id: String,
    pub name: String,
    pub category: String,
    pub count: usize,
    pub cover: Cover,
}

impl Template {
    pub fn read(cx: &mut Context<Forms>) {
        cx.read::<TemplatesList>("", TemplatesListInput {}, |this, answer, cx| {
            if let Ok(TemplatesListOutput { templates }) = answer {
                this.templates = templates.iter().filter_map(Self::of).collect();
                cx.notify();
            }
        });
    }

    fn of(template: &Value) -> Option<Self> {
        let text = |at: &str| template.pointer(at)?.as_str().map(str::to_owned);
        let questions = template["questions"].as_array()?;
        let name = text("/name")?;
        Some(Self {
            id: text("/id")?,
            category: text("/category")?,
            count: questions.len(),
            cover: Cover {
                title: name.clone().into(),
                accent: color(text("/theme/accentColor")).unwrap_or(hsla(0.75, 0.42, 0.46, 1.)),
                ground: color(text("/theme/backgroundColor")).unwrap_or(hsla(0.75, 0.3, 0.96, 1.)),
                picture: text("/theme/headerArtwork").and_then(|name| cover::picture(&name)),
                asks: questions.iter().filter_map(Asked::of).take(2).collect(),
            },
            name,
        })
    }
}

/// `#7440ad` as a color.
pub fn color(text: Option<String>) -> Option<Hsla> {
    let digits = text?.strip_prefix('#')?.to_owned();
    let whole = (digits.len() == 6).then(|| u32::from_str_radix(&digits, 16).ok())??;
    Some(rgb(whole).into())
}

impl Forms {
    /// Makes a form and opens it in the builder.
    pub(crate) fn make(
        &mut self,
        input: FormCreateInput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.making {
            return;
        }
        self.making = true;
        cx.call_in::<FormCreate>(window, input, |this, answer, window, cx| {
            this.making = false;
            match answer {
                Ok(form) => ows_ui::open(Route::of(["forms", &form.id]), window, cx),
                Err(error) => toast_problem(&error, window, cx),
            }
            this.read(cx);
        });
    }

    fn offered(&self) -> impl Iterator<Item = &Template> {
        let hidden = |template: &&Template| !self.hidden.contains(&template.id);
        self.templates.iter().filter(hidden)
    }

    /// A blank form and the first templates, over the person's own forms.
    pub(crate) fn draw_start(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let grid = Grid::of(width);
        let first: Vec<_> = self.offered().take(grid.tiles - 1).collect();
        let cards: Vec<_> = first
            .into_iter()
            .map(|template| self.draw_template(template, grid.tile, cx))
            .collect();
        column()
            .w_full()
            .h(px(grid.strip()))
            .pt(px(16.))
            .gap(px(12.))
            .child(self.draw_start_head(grid, cx))
            .child(
                row()
                    .items_start()
                    .gap(px(GAP))
                    .child(self.draw_blank(grid.tile, cx))
                    .children(cards),
            )
    }

    /// A blank form and every template, over the whole page.
    pub(crate) fn draw_gallery(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let grid = Grid::of(width);
        let all: Vec<_> = self.offered().collect();
        let mut cards = vec![self.draw_blank(grid.tile, cx)];
        for template in all {
            cards.push(self.draw_template(template, grid.tile, cx));
        }
        column()
            .size_full()
            .overflow_y_scrollbar()
            .child(
                column()
                    .px(px(crate::home::EDGE))
                    .pt(px(16.))
                    .pb(px(32.))
                    .gap(px(12.))
                    .child(self.draw_start_head(grid, cx))
                    .child(lines(grid.tiles, cards)),
            )
            .into_any_element()
    }

    fn draw_start_head(&self, grid: Grid, cx: &mut Context<Self>) -> Div {
        let (icon, text) = if self.whole_gallery {
            ("keyboard_arrow_up", "forms.fewerTemplates")
        } else {
            ("keyboard_arrow_down", "forms.templateGallery")
        };
        let title = if self.whole_gallery {
            "forms.templateGallery"
        } else {
            "forms.startNew"
        };
        // The ways beside the first one are quiet: one button of the page is filled.
        let does = |name: &'static str, icon: &str, text| {
            small_button(name)
                .ghost()
                .icon(symbol(icon).size(px(16.)))
                .label(cx.text(text))
        };
        let draft = self
            .drafts
            .then(|| does("draft", "wand_stars", "forms.draftWithAi"));
        let table = does("from-table", "dataset", "forms.fromTable");
        let has_more = self.whole_gallery || self.offered().count() >= grid.tiles;
        row()
            .h(px(28.))
            // The last word ends where the templates do.
            .mr(px(-10.))
            .gap(px(4.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::BOLD)
                    .child(ows_ui::cut::cut(cx.text(title))),
            )
            .children(draft.map(|draft| {
                draft
                    .on_click(cx.listener(|this, _, window, cx| this.draft(window, cx)))
                    .named("draft")
            }))
            .child(
                table
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.ask_for_table(None, None, window, cx);
                    }))
                    .named("from-table"),
            )
            .children(has_more.then(|| {
                small_button("gallery")
                    .ghost()
                    .label(cx.text(text))
                    .child(symbol(icon).size(px(16.)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.whole_gallery = !this.whole_gallery;
                        cx.notify();
                    }))
                    .named("gallery")
            }))
    }

    pub(crate) fn make_blank(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = FormCreateInput {
            title: cx.text("forms.untitled").to_string(),
            ..Default::default()
        };
        self.make(input, window, cx);
    }

    fn draw_blank(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let paint = cx.paint();
        let title = cx.text("forms.blank");
        let sheet = column()
            .size_full()
            .items_center()
            .justify_center()
            .child(symbol("add").size(px(36.)).text_color(paint.primary));
        let about = cx.text("forms.blankLead");
        card("blank", sheet, (title, about), width, cx)
            .on_click(cx.listener(|this, _, window, cx| this.make_blank(window, cx)))
            .named("template blank")
            .into_any_element()
    }

    fn draw_template(&self, template: &Template, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let input = FormCreateInput {
            title: template.name.clone(),
            template_id: Some(template.id.clone()),
            ..Default::default()
        };
        let category = cx.text(&format!("forms.category.{}", template.category));
        let about = cx.text_with(
            "forms.templateAbout",
            &[
                ("category", category.as_ref().into()),
                ("count", template.count.into()),
            ],
        );
        let sheet = template.cover.draw(width - 2.);
        let name = template.name.clone().into();
        card(&template.id, sheet, (name, about), width, cx)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.make(input.clone(), window, cx);
            }))
            .named(format!("template {}", template.id))
            .into_any_element()
    }
}

/// A picture with its name under it, on the ground of the page.
fn card(
    id: &str,
    sheet: Div,
    (name, about): (SharedString, SharedString),
    width: f32,
    cx: &App,
) -> Stateful<Div> {
    let paint = cx.paint();
    column()
        .id(SharedString::from(id.to_owned()))
        .role(gpui::Role::Button)
        .aria_label(name.clone())
        .tab_index(0)
        .group("template")
        .relative()
        .flex_none()
        .w(px(width))
        .cursor_pointer()
        .child(
            div()
                .h(px(high(width)))
                .overflow_hidden()
                .rounded(px(8.))
                .border_1()
                .border_color(paint.card_outline)
                .bg(paint.card)
                .group_hover("template", |sheet| {
                    sheet.border_color(paint.primary).shadow(lifted())
                })
                .child(sheet.rounded(px(7.))),
        )
        .child(
            column()
                .h(px(46.))
                .pt(px(6.))
                .child(
                    div()
                        .truncate()
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(ows_ui::cut::cut(name)),
                )
                .child(quiet(about, cx).truncate()),
        )
        .focus_visible(|card| card.rounded(px(8.)).bg(paint.state_hover))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_gives_its_colors() {
        assert_eq!(color(Some("#ffffff".into())), Some(gpui::white()));
        assert_eq!(color(Some("teal".into())), None);
        assert_eq!(color(None), None);
    }

    #[test]
    fn cards_stand_on_the_lines_of_the_templates() {
        let grid = Grid::of(1074.);
        assert_eq!((grid.tiles, grid.cards), (6, 3));
        assert_eq!(grid.card, grid.tile * 2. + GAP);
        // Two templates of a narrow window would be too much for one card.
        let narrow = Grid::of(785.);
        assert_eq!((narrow.tiles, narrow.cards), (5, 3));
        assert_eq!((Grid::of(700.).tiles, Grid::of(700.).cards), (4, 2));
        assert_eq!((Grid::of(400.).tiles, Grid::of(60.).cards), (2, 1));
    }
}
