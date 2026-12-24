//! The synced folder as the settings, its own page and the first run show it.

use crate::{
    begin::Begin,
    choose::{Choose, whole},
    folder::{Folder, Stands},
    trouble::unfit,
};
use gpui::{
    App, Context, Entity, EventEmitter, PathPromptOptions, Render, Subscription, Window, div,
    prelude::*, px,
};
use gpui_component::scroll::ScrollableElement;
use ows_sync::{
    remote::Id,
    report::State,
    run::{Shown, Sync},
};
use ows_ui::{
    Named, Page, Route, Words,
    cards::{Tone, block, note},
    parts::{
        Ask, card, column, confirm, glyph, heading, main_head, quiet, small_button, toast,
        waiting_rows,
    },
    pieces,
    work::aside,
};
use std::path::PathBuf;

/// How wide the page is at most: its lines are short.
const WIDTH: f32 = 760.;

/// Syncing has begun: the first run goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Begun;
impl EventEmitter<Begun> for SyncFolder {}

pub struct SyncFolder {
    pub(crate) folder: Entity<Folder>,
    pub(crate) begin: Option<Begin>,
    /// The lists the person wants to see all of.
    pub(crate) whole: Vec<&'static str>,
    /// It is an app's page of its own. The settings and the first run have a head over it already.
    alone: bool,
    _changed: Subscription,
}

impl Page for SyncFolder {
    fn go(&mut self, _: &Route, _: &mut Window, _: &mut Context<Self>) {
        // Only the app is opened by an address.
        self.alone = true;
    }
    fn waiting(&self, cx: &App) -> usize {
        match &self.folder.read(cx).stands {
            Stands::On(_, shown) => usize::from(matches!(shown.status.state, State::Asking(_))),
            _ => 0,
        }
    }
}

/// Asks the system for a folder.
pub(crate) fn pick(
    folder: &Entity<Folder>,
    window: &mut Window,
    cx: &mut Context<SyncFolder>,
    then: impl FnOnce(&mut SyncFolder, PathBuf, &mut Window, &mut Context<SyncFolder>) + 'static,
) {
    let picked = folder.read(cx).means.picked.clone();
    let asked = picked.is_none().then(|| {
        cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        })
    });
    cx.spawn_in(window, async move |this, cx| {
        let answer = match asked {
            Some(asked) => asked.await.ok().and_then(Result::ok).flatten(),
            None => picked.map(|picked| vec![picked]),
        };
        if let Some(place) = answer.and_then(|mut paths| paths.pop()) {
            let _ = this.update_in(cx, |this, window, cx| {
                then(this, place, window, cx);
                cx.notify();
            });
        }
    })
    .detach();
}

impl SyncFolder {
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let folder = Folder::of(cx);
        let _changed = cx.observe(&folder, |this, _, cx| this.changed(cx));
        let mut this = Self {
            folder,
            begin: None,
            whole: vec![],
            alone: false,
            _changed,
        };
        this.changed(cx);
        this
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let off = matches!(self.folder.read(cx).stands, Stands::Off);
        if off && self.begin.is_none() {
            self.begin = Some(Begin::new(&self.folder, cx));
        }
        cx.notify();
    }

    pub(crate) fn sync<'a>(&self, cx: &'a App) -> Option<(&'a Sync, &'a Shown)> {
        match &self.folder.read(cx).stands {
            Stands::On(sync, shown) => Some((sync, shown)),
            _ => None,
        }
    }

    /// The person says where the folder is now.
    pub(crate) fn moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        pick(&self.folder, window, cx, |this, place, window, cx| {
            let Some((sync, _)) = this.sync(cx) else {
                return;
            };
            let mut same = vec![sync.moved_to(&place)];
            if Folder::at(&place) != place {
                // They may have named the folder it is in.
                same.push(sync.moved_to(&Folder::at(&place)));
            }
            let same = aside(move || same.into_iter().any(|same| same.recv() == Ok(true)));
            cx.spawn_in(window, async move |_, cx| {
                if same.await == Ok(false) {
                    let _ = cx.update(|window, cx| {
                        toast(cx.text("sync.moved.other"), window, cx);
                    });
                }
            })
            .detach();
        });
    }

    pub(crate) fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, shown)) = self.sync(cx) else {
            return;
        };
        let before: Vec<Id> = shown.places.iter().map(|place| place.id.clone()).collect();
        let means = self.folder.read(cx).means.clone();
        let room = means.files.room(&shown.folder);
        let choose = cx.new(|cx| Choose::new(means.remote, &before, cx));
        let (drawn, this) = (choose.clone(), cx.entity());
        let body = move |_: &mut Window, cx: &mut App| {
            let leaves = before.iter().any(|id| !drawn.read(cx).chosen.contains(id));
            let whole = whole(drawn.read(cx), room, cx);
            column()
                .gap(px(10.))
                .child(drawn.clone())
                .children(whole.map(|(text, _)| quiet(text, cx)))
                .when(leaves, |body| {
                    let leave = cx.text("sync.choose.leave");
                    body.child(note("info", leave, Tone::Look, cx).named("leaves"))
                })
                .into_any_element()
        };
        Ask::new(cx.text("sync.choose.title"), cx.text("sync.choose.save"))
            .width(560.)
            .open(
                body,
                move |_, cx| {
                    let chosen = choose.read(cx).chosen.clone();
                    if chosen.is_empty() {
                        return false;
                    }
                    if let Some((sync, shown)) = this.read(cx).sync(cx) {
                        let before = || shown.places.iter().map(|place| &place.id);
                        for id in before().filter(|id| !chosen.contains(*id)) {
                            sync.leave(id);
                        }
                        for id in chosen.iter().filter(|id| !before().any(|kept| kept == *id)) {
                            sync.keep(id);
                        }
                    }
                    true
                },
                window,
                cx,
            );
    }

    pub(crate) fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let unsent = self.sync(cx).map_or(0, |(_, shown)| shown.unsent);
        let mut lead = cx.text("sync.stop.lead").to_string();
        if unsent > 0 {
            let more = cx.text_with("sync.stop.unsent", &[("count", unsent.into())]);
            lead = format!("{lead} {more}");
        }
        let folder = self.folder.clone();
        confirm(
            cx.text("sync.stop.title"),
            lead,
            cx.text("sync.stop.action"),
            unsent > 0,
            move |_, cx| folder.update(cx, |folder, cx| folder.stop(cx)),
            window,
            cx,
        );
    }

    pub(crate) fn try_again(&self, cx: &App) {
        if let Some((sync, _)) = self.sync(cx) {
            sync.try_again();
        }
    }
}

impl Render for SyncFolder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let folder = self.folder.clone();
        let shown = self.sync(cx).map(|(_, shown)| shown.clone());
        let failed = match &folder.read(cx).stands {
            Stands::Failed(why) => Some(unfit(why, cx)),
            _ => None,
        };
        let body = match (&self.begin, shown, failed) {
            (_, Some(shown), _) => self.on(&shown, cx),
            (_, _, Some(why)) => {
                let again = small_button("retry")
                    .icon(glyph("refresh"))
                    .label(cx.text("sync.tryAgain"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.folder.update(cx, |folder, cx| folder.open(cx));
                    }))
                    .named("retry");
                let title = cx.text("sync.state.failed");
                block(title, None, vec![again.into_any_element()], cx).child(note(
                    "error",
                    why,
                    Tone::Bad,
                    cx,
                ))
            }
            (Some(begin), ..) => self.begin_part(begin, cx),
            _ => card(cx).child(waiting_rows(3)),
        };
        let page = column()
            .id("sync")
            .size_full()
            .overflow_y_scrollbar()
            .child(pieces::page(WIDTH).child(body));
        let page = div().flex_1().min_h_0().child(page);
        let whole = column().size_full().min_w_0();
        if self.alone {
            let head = main_head(cx).child(heading(cx.text("sync.name")));
            whole.child(head).child(pieces::ground(cx).child(page))
        } else {
            whole.child(page)
        }
    }
}
