//! A source an answer rests on, in the call and after it. Each opens with the rights of whoever reads it.

use super::parts::link;
use gpui::{AnyElement, App, IntoElement, ParentElement, SharedString, Styled, div, px};
use ows_api::meet::sources_list::Citation;
use ows_ui::{
    Named, Paints, When, Words, open_link,
    parts::{column, quiet, row, symbol},
};

#[derive(Clone, Debug, Default)]
pub struct Cited {
    id: String,
    kind: String,
    title: String,
    excerpt: String,
    href: Option<String>,
    /// When it was said or written.
    at: Option<i64>,
    /// The reader may not open it, so nothing of it is told but that it is there.
    restricted: bool,
}

impl From<&Citation> for Cited {
    fn from(it: &Citation) -> Self {
        // The workspace has English words for what somebody said or wrote in the call. The kind that stands before it says
        // as much in the person's language, so the name alone is left. Of who spoke it knows no name but only the id
        // that person had in the call, which tells nobody anything.
        let title = match (it.kind.as_str(), &it.speaker) {
            ("transcript", _) => String::new(),
            (_, Some(speaker)) => speaker.clone(),
            _ => it.title.clone(),
        };
        Self {
            id: it.id.clone(),
            kind: it.kind.clone(),
            title,
            excerpt: it.excerpt.clone(),
            href: it.href.clone(),
            at: it.at,
            restricted: it.restricted == Some(true),
        }
    }
}

impl Cited {
    pub fn draw(self, cx: &App) -> AnyElement {
        if self.restricted {
            return row()
                .gap(px(6.))
                .child(symbol("lock").size(px(16.)))
                .child(quiet(cx.text("meet.sources.restricted"), cx))
                .into_any_element();
        }
        let kind = cx.text(&format!("meet.sources.kind.{}", self.kind));
        let title: SharedString = self.title.into();
        let title = match self.href {
            Some(href) => link(
                SharedString::from(self.id),
                title.clone(),
                move |_, window, cx| open_link(&href, window, cx),
                cx,
            )
            .named(format!("source {title}"))
            .into_any_element(),
            None => div().child(title).into_any_element(),
        };
        let at = self.at.map(|at| quiet(cx.clock().time(at), cx).flex_none());
        let line = cx.paint().outline_variant;
        let said = (!self.excerpt.is_empty()).then(|| {
            let words = quiet(self.excerpt, cx);
            words.pl(px(8.)).border_l_2().border_color(line)
        });
        column()
            .gap(px(2.))
            .child(
                row()
                    .gap(px(8.))
                    .child(quiet(kind, cx).flex_none())
                    .child(div().min_w_0().child(title))
                    .children(at),
            )
            .children(said)
            .into_any_element()
    }
}
