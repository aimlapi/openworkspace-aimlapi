//! A number one app wants called and another one calls. It is handed over here and stands in no address: a person's
//! number is nobody's business who sees where the client was.

use crate::{Route, workspace::open};
use gpui::{App, Global, Window};
use std::time::{Duration, Instant};

/// What nobody took by then was meant for something else.
const KEPT: Duration = Duration::from_secs(10);

struct Wanted(Option<(String, Instant)>);
impl Global for Wanted {}

/// Leads to the place for calls with this number in its field. Nothing is dialed: the person does that there.
pub fn dial(number: impl Into<String>, window: &mut Window, cx: &mut App) {
    cx.set_global(Wanted(Some((number.into(), Instant::now()))));
    open(Route::of(["meet", "calls"]), window, cx);
}

/// The number that is wanted, once.
pub fn wanted(cx: &mut App) -> Option<String> {
    let kept = cx.has_global::<Wanted>().then(|| cx.global_mut::<Wanted>());
    let (number, since) = kept?.0.take()?;
    (since.elapsed() < KEPT).then_some(number)
}
