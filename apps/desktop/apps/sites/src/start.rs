//! Starting a site: from nothing or from a template, with the pictures the page shows of them.

use crate::Sites;
use gpui::{
    AnyElement, App, Context, Div, FontWeight, Image, ImageFormat, IntoElement, ObjectFit, Role,
    SharedString, Stateful, Window, div, img, prelude::*, px,
};
use gpui_component::{button::ButtonVariants, scroll::ScrollableElement};
use ows_api::sites::{ProjectCreate, ProjectCreateInput};
use ows_ui::{
    Calls, Named, Paints, Route, Words,
    parts::{column, lifted, quiet, row, small_button, symbol, toast_problem},
};
use std::sync::{Arc, LazyLock};

/// The space between what stands beside each other.
pub const GAP: f32 = 16.;
/// The least room a template needs, and a card of a site.
const TILE: f32 = 140.;
const CARD: f32 = 226.;

/// How the page is divided. The cards stand on the lines of the templates over them: each takes the room of two, or of
/// one where that is enough.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub tiles: usize,
    pub tile: f32,
    pub cards: usize,
    pub card: f32,
}
impl Grid {
    pub fn of(width: f32) -> Self {
        let fit = ((width + GAP) / (TILE + GAP)) as usize;
        let tiles = (fit / 2 * 2).clamp(2, 8);
        // Half pixels are what a screen can draw: the lines of the cards and of the templates stay the same.
        let tile = ((width - GAP * (tiles - 1) as f32) * 2. / tiles as f32).floor() / 2.;
        let (cards, card) = if tile < CARD {
            (tiles / 2, tile * 2. + GAP)
        } else {
            (tiles, tile)
        };
        Self {
            tiles,
            tile,
            cards,
            card,
        }
    }
    /// The height of the strip over the sites.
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

/// A template's id, its category and its picture. The names are the client's texts.
macro_rules! templates {
    ($($id:literal $category:literal),* $(,)?) => {
        [$(($id, $category, include_bytes!(concat!(
            "../../../../../modules/sites/client/covers/", $id, ".webp"
        )).as_slice())),*]
    };
}
type Template = (&'static str, &'static str, Arc<Image>);
static TEMPLATES: LazyLock<Vec<Template>> = LazyLock::new(|| {
    let all = templates![
        "growth" "reports",
        "revenue" "reports",
        "studio" "business",
        "folio" "portfolio",
        "hub" "team",
        "services" "team",
        "negative" "portfolio",
        "lightbox" "portfolio",
        "type" "personal",
        "cinema" "portfolio",
        "projects" "portfolio",
        "advisor" "business",
        "tower" "business",
        "mood" "portfolio",
        "crimson" "portfolio",
        "puppet" "portfolio",
        "valley" "products",
        "blueprint" "products",
        "citrus" "team",
        "launch" "products",
    ];
    all.into_iter()
        .map(|(id, category, picture)| {
            let picture = Image::from_bytes(ImageFormat::Webp, picture.to_vec());
            (id, category, Arc::new(picture))
        })
        .collect()
});

impl Sites {
    /// Makes a site and opens its editor.
    fn make(
        &mut self,
        template: &'static str,
        name: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.making {
            return;
        }
        self.making = true;
        let input = ProjectCreateInput {
            name: name.to_string(),
            template: Some(template.into()),
            ..Default::default()
        };
        cx.call_in::<ProjectCreate>(window, input, |this, answer, window, cx| {
            this.making = false;
            match answer {
                Ok(site) => ows_ui::open(Route::of(["file", &site.id]), window, cx),
                Err(error) => toast_problem(&error, window, cx),
            }
            this.read(cx);
        });
    }

    pub(crate) fn make_blank(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.make("blank", cx.text("sites.untitled"), window, cx);
    }

    /// A blank site and the first templates, over the person's own sites.
    pub(crate) fn draw_start(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let grid = Grid::of(width);
        let first = TEMPLATES.iter().take(grid.tiles - 1);
        let cards: Vec<_> = first
            .map(|template| self.draw_template(template, grid.tile, cx))
            .collect();
        column()
            .w_full()
            .h(px(grid.strip()))
            .pt(px(16.))
            .gap(px(12.))
            .child(self.draw_start_head(cx))
            .child(
                row()
                    .items_start()
                    .gap(px(GAP))
                    .child(self.draw_blank(grid.tile, cx))
                    .children(cards),
            )
    }

    /// A blank site and every template, over the whole page.
    pub(crate) fn draw_gallery(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let grid = Grid::of(width);
        let mut cards = vec![self.draw_blank(grid.tile, cx)];
        for template in TEMPLATES.iter() {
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
                    .child(self.draw_start_head(cx))
                    .child(lines(grid.tiles, cards)),
            )
            .into_any_element()
    }

    fn draw_start_head(&self, cx: &mut Context<Self>) -> Div {
        let (title, icon, text) = if self.whole_gallery {
            (
                "sites.templateGallery",
                "keyboard_arrow_up",
                "sites.fewerTemplates",
            )
        } else {
            (
                "sites.startNew",
                "keyboard_arrow_down",
                "sites.templateGallery",
            )
        };
        row()
            .h(px(28.))
            // The last word ends where the templates do.
            .mr(px(-10.))
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::BOLD)
                    .child(ows_ui::cut::cut(cx.text(title))),
            )
            .child(
                small_button("gallery")
                    .ghost()
                    .label(cx.text(text))
                    .child(symbol(icon).size(px(16.)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.whole_gallery = !this.whole_gallery;
                        cx.notify();
                    }))
                    .named("gallery"),
            )
    }

    fn draw_blank(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let paint = cx.paint();
        let sheet = column()
            .size_full()
            .items_center()
            .justify_center()
            .child(symbol("add").size(px(36.)).text_color(paint.primary));
        let says = (cx.text("sites.blank"), cx.text("sites.blankLead"));
        card("blank", sheet, says, width, cx)
            .on_click(cx.listener(|this, _, window, cx| this.make_blank(window, cx)))
            .named("template blank")
            .into_any_element()
    }

    fn draw_template(
        &self,
        (id, category, picture): &Template,
        width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = *id;
        let name = cx.text(&format!("sites.template.{id}"));
        let category = cx.text(&format!("sites.category.{category}"));
        // What overflows is cut off straight: the picture has the round corners itself, and just the size of its frame.
        let picture = img(picture.clone())
            .w(px(width - 2.))
            .h(px(high(width) - 2.))
            .rounded(px(7.))
            .object_fit(ObjectFit::Fill);
        let sheet = div().size_full().child(picture);
        card(id, sheet, (name.clone(), category), width, cx)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.make(id, name.clone(), window, cx);
            }))
            .named(format!("template {id}"))
            .into_any_element()
    }
}

/// A picture with its name under it, on the ground of the page.
fn card(
    id: &'static str,
    sheet: Div,
    (name, about): (SharedString, SharedString),
    width: f32,
    cx: &App,
) -> Stateful<Div> {
    let paint = cx.paint();
    column()
        .id(id)
        .role(Role::Button)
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
                .child(sheet),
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
    fn cards_stand_on_the_lines_of_the_templates() {
        let grid = Grid::of(1074.);
        assert_eq!((grid.tiles, grid.cards), (6, 3));
        assert_eq!(grid.card, grid.tile * 2. + GAP);
        // Where there is much room a card is as wide as a template, and a page is never without either.
        let wide = Grid::of(2200.);
        assert_eq!((wide.tiles, wide.cards, wide.card), (8, 8, wide.tile));
        assert_eq!((Grid::of(400.).tiles, Grid::of(60.).cards), (2, 1));
    }

    #[test]
    fn templates_are_the_pages() {
        let page = include_str!("../../../../../modules/sites/client/starter-titles.ts");
        let ids: Vec<_> = page
            .lines()
            .filter_map(|line| line.trim().strip_prefix("{ id: \"")?.split('"').next())
            .collect();
        let ours: Vec<_> = TEMPLATES.iter().map(|template| template.0).collect();
        assert_eq!(ours, ids);
        for (id, category, _) in TEMPLATES.iter() {
            for text in [
                format!("sites.template.{id}"),
                format!("sites.category.{category}"),
            ] {
                assert!(include_str!("../texts/en.json").contains(&format!("\"{text}\"")));
            }
        }
    }
}
