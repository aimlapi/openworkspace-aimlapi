//! Beginning: where the folder is, and what is kept in it.

use crate::{
    choose::{Choose, whole},
    folder::Folder,
    on::folder_tile,
    trouble::unfit,
    view::{SyncFolder, pick},
};
use gpui::{Context, Entity, FontWeight, SharedString, Styled, Window, div, prelude::*, px};
use gpui_component::{Disableable, button::ButtonVariants};
use ows_sync::folder::Unfit;
use ows_ui::{
    Named, Paints, Words,
    cards::{Tone, block, line, note},
    parts::{column, glyph, quiet, row, small_button},
    pieces::{app_color, soft_tile},
};
use std::path::{Path, PathBuf};

/// What is chosen before there is a synced folder.
pub struct Begin {
    pub folder: PathBuf,
    pub choose: Entity<Choose>,
    room: Option<u64>,
    unfit: Option<Unfit>,
    beginning: bool,
}

impl Begin {
    pub fn new(folder: &Entity<Folder>, cx: &mut Context<SyncFolder>) -> Self {
        let means = folder.read(cx).means.clone();
        let choose = cx.new(|cx| Choose::new(means.remote, &[String::new()], cx));
        cx.observe(&choose, |_, _, cx| cx.notify()).detach();
        Self {
            folder: Folder::at(&means.place),
            choose,
            room: means.files.room(&means.place),
            unfit: None,
            beginning: false,
        }
    }
}

impl SyncFolder {
    fn place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        pick(&self.folder, window, cx, |this, place, _, cx| {
            let room = this.folder.read(cx).means.files.room(&place);
            if let Some(begin) = &mut this.begin {
                (begin.folder, begin.room, begin.unfit) = (Folder::at(&place), room, None);
            }
        });
    }

    /// `merge` takes a folder that has files in it already.
    fn start(&mut self, merge: bool, cx: &mut Context<Self>) {
        let Some(begin) = &mut self.begin else {
            return;
        };
        let places: Vec<_> = begin.choose.read(cx).chosen.iter().cloned().collect();
        if begin.beginning || places.is_empty() {
            return;
        }
        (begin.beginning, begin.unfit) = (true, None);
        let folder = begin.folder.clone();
        let this = cx.weak_entity();
        self.folder.update(cx, |synced, cx| {
            synced.found(folder, places, merge, cx, move |unfit, cx| {
                let _ = this.update(cx, |this, cx| this.began(unfit, cx));
            });
        });
        cx.notify();
    }
    fn began(&mut self, unfit: Option<Unfit>, cx: &mut Context<Self>) {
        match unfit {
            None => {
                self.begin = None;
                cx.emit(crate::Begun);
            }
            Some(unfit) => {
                if let Some(begin) = &mut self.begin {
                    (begin.beginning, begin.unfit) = (false, Some(unfit));
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn begin_part(&self, begin: &Begin, cx: &mut Context<Self>) -> gpui::Div {
        column()
            .gap(px(16.))
            .child(
                row()
                    .gap(px(12.))
                    .pb(px(4.))
                    .child(soft_tile("cloud_sync", app_color("sync"), 44., cx))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .line_height(px(28.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(cx.text("sync.begin.title")),
                            )
                            .child(
                                div()
                                    .text_color(cx.paint().on_surface_variant)
                                    .child(cx.text("sync.begin.lead")),
                            ),
                    ),
            )
            .child(self.draw_where(begin, cx))
            .child(self.draw_what(begin, cx))
    }

    /// The folder on this computer, and why it cannot be the one.
    fn draw_where(&self, begin: &Begin, cx: &mut Context<Self>) -> gpui::Div {
        let name = begin.folder.file_name().map(|name| name.to_string_lossy());
        let change = small_button("place")
            .label(cx.text("sync.begin.change"))
            .on_click(cx.listener(|this, _, window, cx| this.place(window, cx)))
            .named("place")
            .into_any_element();
        let unfit = begin.unfit.as_ref().map(|why| {
            let tone = match why {
                Unfit::NotEmpty | Unfit::InCloud(_) => Tone::Look,
                _ => Tone::Bad,
            };
            note("warning", unfit(why, cx), tone, cx).named("unfit")
        });
        block(cx.text("sync.begin.where"), None, vec![], cx)
            .child(line(
                Some(folder_tile("folder-fill", cx).into_any_element()),
                name.unwrap_or_default().into_owned(),
                [short(&begin.folder)],
                vec![change],
                cx,
            ))
            .children(unfit)
    }

    /// What of Drive is kept in it, how much that is, and the beginning.
    fn draw_what(&self, begin: &Begin, cx: &mut Context<Self>) -> gpui::Div {
        let paint = cx.paint();
        let none = begin.choose.read(cx).chosen.is_empty();
        let foot = if none {
            Some((cx.text("sync.begin.none"), false))
        } else {
            whole(begin.choose.read(cx), begin.room, cx)
        };
        let fits = none || foot.as_ref().is_none_or(|(_, fits)| *fits);
        let merge = matches!(begin.unfit, Some(Unfit::NotEmpty));
        let words = if merge {
            "sync.begin.anyway"
        } else {
            "sync.begin"
        };
        let button = small_button("begin")
            .primary()
            .icon(glyph("cloud_sync"))
            .label(cx.text(words))
            .loading(begin.beginning)
            .disabled(none || !fits || begin.beginning)
            .named("begin")
            .on_click(cx.listener(move |this, _, _, cx| this.start(merge, cx)));
        block(cx.text("sync.begin.what"), None, vec![], cx)
            .child(begin.choose.clone())
            .child(
                row()
                    .gap(px(16.))
                    .pt(px(12.))
                    .border_t_1()
                    .border_color(paint.divider_soft)
                    .child(div().flex_1().min_w_0().children(foot.map(|(text, fits)| {
                        quiet(text, cx).when(!fits, |text| text.text_color(paint.error))
                    })))
                    .child(button),
            )
    }
}

/// A path as people read it: their own folder is `~`.
pub fn short(path: &Path) -> SharedString {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let inside = home.and_then(|home| path.strip_prefix(home).ok().map(Path::to_owned));
    match inside {
        Some(inside) => format!("~/{}", inside.display()).into(),
        None => path.display().to_string().into(),
    }
}
