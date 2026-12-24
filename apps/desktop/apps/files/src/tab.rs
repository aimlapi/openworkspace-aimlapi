//! One file that is open.

use crate::Files;
use gpui::{App, AppContext, Context, Entity, Hsla, SharedString, Subscription, Window};
use ows_ui::{Paints, Route, look::hsla, palette::AVATARS, pieces::app_color};
use ows_web::{Happened, Part, WebPage};

pub struct Tab {
    pub id: String,
    /// Where in the file it stands: at a comment, or on a slide.
    pub route: Route,
    /// Empty until the server or the page says it.
    pub name: SharedString,
    pub kind: SharedString,
    /// None until the file is known, and while it is put away.
    pub page: Option<Entity<WebPage>>,
    pub looked: usize,
    heard: Option<Subscription>,
}

/// What a recording's page has besides the recording (`modules/meet/client/RecordingFile.tsx`): the bar of the app it
/// belongs to and the way back to it. The client has its own.
const RECORDING_BAR: &[&str] = &[".ph-bar", ".mr-file-back"];

impl Tab {
    pub fn new(id: String, route: Route) -> Self {
        Self {
            id,
            route,
            name: SharedString::default(),
            kind: SharedString::default(),
            page: None,
            looked: 0,
            heard: None,
        }
    }

    pub fn go(&mut self, route: Route, window: &mut Window, cx: &mut Context<Files>) {
        // A link to the file and nothing in it leaves the person where they are.
        if route.query.is_empty() && route.path.len() == 2 {
            return;
        }
        self.route = route.clone();
        if let Some(page) = &self.page {
            page.update(cx, |page, cx| page.go(route, window, cx));
        }
    }

    pub fn wake(&mut self, frames: Vec<String>, window: &mut Window, cx: &mut Context<Files>) {
        let place = format!("file/{}", self.id);
        let route = self.route.clone();
        let page = cx.new(|cx| match self.kind.as_str() {
            "recording" => {
                let part = Part {
                    still: false,
                    hides: RECORDING_BAR,
                };
                WebPage::within(&[&place], route, part, window, cx)
            }
            _ => WebPage::framing(&[&place], route, frames, window, cx),
        });
        let id = self.id.clone();
        self.heard = Some(
            cx.subscribe(&page, move |this, _, happened, cx| match happened {
                Happened::Titled(_) => this.name_again(&id, cx),
                Happened::Moved(route) => {
                    if let Some(tab) = this.tab_mut(&id) {
                        tab.route = route.clone();
                    }
                }
            }),
        );
        self.page = Some(page);
    }

    pub fn sleep(&mut self) {
        self.page = None;
        self.heard = None;
    }

    /// The icon of its kind, filled, and its color, both as Drive shows them.
    pub fn look(&self, cx: &App) -> (&'static str, Hsla) {
        let paint = cx.paint();
        let of = |at: usize| hsla(AVATARS[at]);
        match self.kind.as_str() {
            "doc" => ("description-fill", paint.file_icon_document),
            "smartdoc" => ("article-fill", paint.file_icon_media),
            "sheet" => ("table-fill", paint.file_icon_sheet),
            "slide" => ("slideshow-fill", paint.file_icon_slide),
            "base" => ("database-fill", of(4)),
            "board" => ("draw-fill", of(3)),
            "pdf" => ("picture_as_pdf-fill", paint.file_icon_pdf),
            "site" => ("web-fill", app_color("sites")),
            "form" => ("ballot-fill", app_color("forms")),
            "recording" => ("video_file-fill", paint.error),
            _ => ("draft-fill", of(7)),
        }
    }
}
