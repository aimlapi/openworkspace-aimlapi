//! What a form looks like, drawn small: its picture, its colors, its name and what it asks first. The page draws the
//! same (`modules/forms/contracts/cover.ts`), and the workspace makes such a picture of every form that was saved.

use gpui::{
    AnyElement, Div, FontWeight, Hsla, Image, ImageFormat, ObjectFit, SharedString, div, hsla, img,
    prelude::*, px,
};
use ows_ui::parts::{column, row, symbol};
use serde_json::Value;
use std::sync::{Arc, LazyLock};

/// The page draws on a sheet of this width, and everything on it is measured by that.
pub const SHEET: f32 = 320.;
/// From the edge of the sheet to what stands on it.
pub const EDGE: f32 = 18.;

/// The pictures of the page's templates (`modules/forms/client/headers`), made as small as they are shown here: the
/// page's own weigh four times as much, which every package would carry.
macro_rules! pictures {
    ($($id:literal),* $(,)?) => {
        [$(($id, include_bytes!(concat!("../covers/", $id, ".jpg")).as_slice())),*]
    };
}
static PICTURES: LazyLock<Vec<(&str, Arc<Image>)>> = LazyLock::new(|| {
    let all = pictures![
        "beta-feedback",
        "cake-order",
        "course-evaluation",
        "creative-workshop",
        "customer-feedback",
        "design-brief",
        "employee-pulse",
        "event-registration",
        "expense-request",
        "flower-order",
        "it-support",
        "job-application",
        "knowledge-quiz",
        "photo-booking",
        "restaurant-reservation",
        "sports-club",
        "time-off",
        "travel-signup",
        "volunteer-signup",
        "wedding-rsvp",
    ];
    let read = |(id, bytes): (&'static str, &[u8])| {
        (
            id,
            Arc::new(Image::from_bytes(ImageFormat::Jpeg, bytes.to_vec())),
        )
    };
    all.into_iter().map(read).collect()
});

/// The picture the page has under this name.
pub fn picture(name: &str) -> Option<Arc<Image>> {
    let mut all = PICTURES.iter();
    all.find(|one| one.0 == name).map(|one| one.1.clone())
}

/// A question as far as it is seen on so small a sheet.
pub struct Asked {
    title: SharedString,
    kind: String,
    required: bool,
    choices: Vec<SharedString>,
    scale: usize,
}
impl Asked {
    pub fn of(question: &Value) -> Option<Self> {
        let choices = question["options"].as_array().into_iter().flatten();
        let choices = choices.filter_map(|one| Some(one["label"].as_str()?.to_owned().into()));
        let most = |key: &str| question[key].as_u64();
        Some(Self {
            title: question["title"].as_str()?.to_owned().into(),
            kind: question["type"].as_str().unwrap_or_default().to_owned(),
            required: question["required"] == true,
            choices: choices.take(2).collect(),
            scale: most("ratingMax").or(most("scaleMax")).unwrap_or(5).min(10) as usize,
        })
    }
}

pub struct Cover {
    pub title: SharedString,
    pub accent: Hsla,
    pub ground: Hsla,
    pub picture: Option<Arc<Image>>,
    pub asks: Vec<Asked>,
}

impl Cover {
    /// The sheet, drawn as wide as `width`, and three quarters as high. Two questions stand whole on it.
    ///
    /// A form is a light page in every look, so the colors here are its own.
    pub fn draw(&self, width: f32) -> Div {
        let at = |size: f32| px(size * width / SHEET);
        let ink = hsla(0., 0., 0.13, 1.);
        let line = hsla(0., 0., 0.6, 1.);
        let part = || {
            column()
                .flex_none()
                .rounded(at(6.))
                .overflow_hidden()
                .border_1()
                .border_color(hsla(0., 0., 0.87, 1.))
                .bg(gpui::white())
        };
        // Under a picture there is less room for the rest.
        let (top, title_high, asks_high, gap) = if self.picture.is_some() {
            (6., 38., 48., 6.)
        } else {
            (14., 48., 56., 10.)
        };
        let title = part()
            .h(at(title_high))
            .child(
                div()
                    .flex_none()
                    .h(at(5.))
                    .rounded_t(at(5.))
                    .bg(self.accent),
            )
            .child(
                row().flex_1().px(at(14.)).child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(at(17.))
                        .line_height(at(24.))
                        .font_weight(FontWeight::BOLD)
                        .child(ows_ui::cut::cut(self.title.clone())),
                ),
            );
        let asks = self.asks.iter().take(2).map(|asked| {
            part()
                .h(at(asks_high))
                .px(at(14.))
                .justify_center()
                .gap(at(3.))
                .child(
                    row()
                        .gap(at(4.))
                        .text_size(at(13.))
                        .line_height(at(18.))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .child(ows_ui::cut::cut(asked.title.clone())),
                        )
                        .children(asked.required.then(|| {
                            div()
                                .flex_none()
                                .text_color(hsla(0.01, 0.73, 0.41, 1.))
                                .child("*")
                        })),
                )
                .child(self.answer(asked, &at, line))
        });
        // What it asks is not known of every form: then there are lines where the questions stand.
        let unknown = self.asks.is_empty().then(|| {
            [0.62, 0.48].map(|wide| {
                part()
                    .h(at(asks_high))
                    .px(at(14.))
                    .justify_center()
                    .gap(at(10.))
                    .child(
                        div()
                            .h(at(7.))
                            .w(gpui::relative(wide))
                            .rounded_full()
                            .bg(ink.opacity(0.18)),
                    )
                    .child(div().h(px(1.)).w(gpui::relative(0.6)).bg(ink.opacity(0.18)))
            })
        });
        let picture = self.picture.clone().map(|picture| {
            img(picture)
                .flex_none()
                .w_full()
                .h(at(82.))
                .rounded_t(px(7.))
                .object_fit(ObjectFit::Cover)
        });
        column()
            .size_full()
            .bg(self.ground)
            .text_color(ink)
            .children(picture)
            .child(
                column()
                    .px(at(EDGE))
                    .pt(at(top))
                    .gap(at(gap))
                    .child(title)
                    .children(asks)
                    .children(unknown.into_iter().flatten()),
            )
    }

    fn answer(&self, asked: &Asked, at: &impl Fn(f32) -> gpui::Pixels, line: Hsla) -> AnyElement {
        let circle = || {
            div()
                .flex_none()
                .size(at(10.))
                .border_1()
                .border_color(line)
                .rounded_full()
        };
        match asked.kind.as_str() {
            "rating" => row()
                .gap(at(4.))
                .children((0..asked.scale).map(|_| {
                    symbol("star-fill")
                        .flex_none()
                        .size(at(15.))
                        .text_color(self.accent)
                }))
                .into_any_element(),
            "linear_scale" => row()
                .h(at(15.))
                .gap(at(9.))
                .children((0..asked.scale).map(|_| circle()))
                .into_any_element(),
            "multiple_choice" | "checkboxes" => row()
                .gap(at(10.))
                .children(asked.choices.iter().map(|choice| {
                    let mark = if asked.kind == "checkboxes" {
                        circle().rounded(at(2.))
                    } else {
                        circle()
                    };
                    row().flex_1().min_w_0().gap(at(5.)).child(mark).child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(at(12.))
                            .line_height(at(16.))
                            .child(ows_ui::cut::cut(choice.clone())),
                    )
                }))
                .into_any_element(),
            _ => div()
                .mt(at(10.))
                .h(px(1.))
                .w(gpui::relative(0.55))
                .bg(line)
                .into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_picture_of_the_page_is_here() {
        let page = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../../modules/forms/client/headers"
        );
        let mut names: Vec<_> = std::fs::read_dir(page)
            .expect("the page's pictures")
            .filter_map(|one| {
                let name = one.ok()?.file_name().into_string().ok()?;
                Some(name.strip_suffix(".webp")?.to_owned())
            })
            .collect();
        names.sort();
        let ours: Vec<_> = PICTURES.iter().map(|one| one.0.to_owned()).collect();
        assert_eq!(ours, names);
        assert!(picture("nothing").is_none());
    }

    #[test]
    fn a_question_brings_what_is_seen_of_it() {
        let asked = Asked::of(&json!({
            "title": "Overall", "type": "linear_scale", "required": true, "scaleMax": 100,
            "options": [{ "label": "a" }, { "label": "b" }, { "label": "c" }],
        }))
        .expect("a question");
        assert!(asked.required && asked.scale == 10);
        assert_eq!(asked.choices.len(), 2);
        assert!(Asked::of(&json!({ "type": "rating" })).is_none());
    }
}
