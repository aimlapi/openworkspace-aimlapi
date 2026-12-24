//! A call somebody goes into by what they press in the client, whichever app that stands in. The address of a call only
//! leads to its lobby, whoever wrote it: what was pressed is handed over here, inside the program, and no address can say
//! it.

use crate::{Route, workspace::open};
use gpui::{App, Global, Window};
use std::time::{Duration, Instant};

/// What nobody took by then was meant for something else.
const KEPT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    Join,
    /// Yes, to somebody who rings.
    Answer,
}

#[derive(Default)]
struct Wanted(Option<(String, Pressed, Instant)>);
impl Global for Wanted {}

impl Wanted {
    /// It counts once, for its own call, and for a moment.
    fn take(&mut self, call: &str, now: Instant) -> Option<Pressed> {
        let (wanted, pressed, since) = self.0.take()?;
        (wanted == call && now.duration_since(since) < KEPT).then_some(pressed)
    }
}

/// Goes into a call, because the person said so just now.
pub fn join(call: impl Into<String>, window: &mut Window, cx: &mut App) {
    hand(call.into(), Pressed::Join, window, cx);
}
/// The same for a call that rings.
pub fn answer(call: impl Into<String>, window: &mut Window, cx: &mut App) {
    hand(call.into(), Pressed::Answer, window, cx);
}

fn hand(call: String, pressed: Pressed, window: &mut Window, cx: &mut App) {
    let route = Route::of(["meet", "call", &call]);
    cx.set_global(Wanted(Some((call, pressed, Instant::now()))));
    open(route, window, cx);
}

/// What was pressed for this call, for whoever its address led to. Nothing was, where it came from a link.
pub fn pressed(call: &str, cx: &mut App) -> Option<Pressed> {
    cx.default_global::<Wanted>().take(call, Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_pressed_counts_once_for_its_call_and_for_a_moment() {
        let now = Instant::now();
        let press = || Wanted(Some(("a".into(), Pressed::Answer, now)));
        let mut wanted = press();
        assert_eq!(wanted.take("a", now), Some(Pressed::Answer));
        assert_eq!(wanted.take("a", now), None);
        // A link that comes between leads elsewhere, and what was pressed is not kept for later.
        let mut wanted = press();
        assert_eq!(wanted.take("b", now), None);
        assert_eq!(wanted.take("a", now), None);
        assert_eq!(press().take("a", now + KEPT), None);
    }
}
