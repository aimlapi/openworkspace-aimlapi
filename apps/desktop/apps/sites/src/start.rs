//! Starting a site: from nothing or from a template, with the pictures the page shows of them.

use crate::Sites;
use gpui::{
    AnyElement, App, Context, Div, FontWeight, Image, ImageFormat, IntoElement, ObjectFit, Role,
    SharedString, Stateful, Window, div, img, prelude::*, px,
};
use gpui_component::scroll::ScrollableElement;
use ows_api::sites::{ProjectCreate, ProjectCreateInput};
use ows_ui::{
    Calls, Named, Paints, Route, Words,
    parts::{column, lifted, quiet, row, small_button, symbol, toast_problem},
};
use std::sync::{Arc, LazyLock};

/// How the templates stand beside each other: as many as fit into the width there is, at most a blank site and five.
pub const GAP: f32 = 16.;
const MOST: usize = 6;
const NARROWEST: f32 = 148.;

/// How many cards fit beside each other into a width, and how wide each is then.
pub fn columns(width: f32, narrowest: f32, most: usize) -> (usize, f32) {
    let many = (((width + GAP) / (narrowest + GAP)) as usize).clamp(1, most);
    // Whole pixels: a hair too much would send the last card of a line to the next one.
    let card = (width - GAP * (many - 1) as f32) / many as f32;
    (many, card.floor())
}
/// How high the picture of a template is: the pictures are four to three.
fn high(card: f32) -> f32 {
    (card * 0.72).round()
}
/// The height of the strip over the sites.
pub fn strip(width: f32) -> f32 {
    16. + 28. + 12. + high(columns(width, NARROWEST, MOST).1) + 46. + 12.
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
        let (many, card) = columns(width, NARROWEST, MOST);
        let first = TEMPLATES.iter().take(many - 1);
        let cards: Vec<_> = first
            .map(|template| self.draw_template(template, card, cx))
            .collect();
        column()
            .w_full()
            .h(px(strip(width)))
            .pt(px(16.))
            .gap(px(12.))
            .child(self.draw_start_head(cx))
            .child(
                row()
                    .items_start()
                    .gap(px(GAP))
                    .child(self.draw_blank(card, cx))
                    .children(cards),
            )
    }

    /// A blank site and every template, over the whole page.
    pub(crate) fn draw_gallery(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let (_, card) = columns(width, NARROWEST, MOST);
        let cards: Vec<_> = TEMPLATES
            .iter()
            .map(|template| self.draw_template(template, card, cx))
            .collect();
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
                    .child(
                        row()
                            .items_start()
                            .flex_wrap()
                            .gap(px(GAP))
                            .child(self.draw_blank(card, cx))
                            .children(cards),
                    ),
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
                    .icon(symbol(icon).size(px(16.)))
                    .label(cx.text(text))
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
        // What overflows is cut off straight: the picture has the round corners itself.
        let picture = img(picture.clone())
            .size_full()
            .rounded(px(7.))
            .object_fit(ObjectFit::Cover);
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
                .px(px(2.))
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
