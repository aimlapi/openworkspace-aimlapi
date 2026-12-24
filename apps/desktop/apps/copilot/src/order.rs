//! In which order a conversation stands: the turns, and between them what the person's agent told of its own accord,
//! by when it came.

use crate::{notices::Notices, talk::Talk};
use gpui::{App, Context, Entity};

/// What one entry of the list shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Told(usize),
    Turn(usize),
    /// The question that is on its way.
    Pending,
}

/// What was told stands between the turns by when it came, both with the earliest first.
fn placed(turns: &[f64], told: &[f64], pending: bool) -> Vec<Place> {
    let mut order = Vec::with_capacity(turns.len() + told.len() + 1);
    let mut left = told.iter().enumerate().peekable();
    for (at, began) in turns.iter().enumerate() {
        while let Some((at, _)) = left.next_if(|(_, came)| *came < began) {
            order.push(Place::Told(at));
        }
        order.push(Place::Turn(at));
    }
    order.extend(left.map(|(at, _)| Place::Told(at)));
    order.extend(pending.then_some(Place::Pending));
    order
}

impl Talk {
    /// Takes what the person's agent tells into the conversation.
    pub fn hears(&mut self, notices: Entity<Notices>, cx: &mut Context<Self>) {
        let changed = cx.observe(&notices, |this, _, cx| this.measure(cx));
        self.subscriptions.push(changed);
        self.notices = Some(notices);
    }

    pub fn placed(&self, cx: &App) -> Vec<Place> {
        let turns = self.rows.iter().map(|row| row.turn.run.started_at);
        let turns: Vec<_> = turns.collect();
        let told = self.notices.as_ref().map(|notices| {
            let all = notices.read(cx).all.iter();
            all.map(|notice| notice.at as f64).collect::<Vec<_>>()
        });
        placed(&turns, &told.unwrap_or_default(), self.pending.is_some())
    }
    pub fn place(&self, at: usize) -> Option<Place> {
        self.order.get(at).copied()
    }
    pub fn place_of(&self, run: &str) -> Option<usize> {
        let at = self.rows.iter().position(|row| row.turn.run.id == run)?;
        self.order
            .iter()
            .position(|place| *place == Place::Turn(at))
    }

    /// The last turn that has an answer, and when it was asked.
    fn answered(&self) -> Option<(usize, f64)> {
        let mut rows = self.rows.iter().enumerate().rev();
        let last = rows.find(|(_, row)| row.turn.ended() && !row.turn.run.answer.trim().is_empty());
        last.map(|(at, row)| (at, row.turn.run.started_at))
    }
    pub fn answered_at(&self) -> f64 {
        self.answered().map_or(0., |(_, when)| when)
    }
    /// Whether a turn is the last thing the assistant said here: only about that is anyone asked.
    pub fn is_latest(&self, at: usize, cx: &App) -> bool {
        let told = self.notices.as_ref();
        let told = told.map_or(0., |notices| notices.read(cx).last_at());
        (self.answered()).is_some_and(|(last, when)| last == at && when > told)
    }
}

#[cfg(test)]
mod tests {
    use super::{Place::*, placed};

    #[test]
    fn what_was_told_stands_between_the_turns() {
        let order = placed(&[10., 20.], &[5., 12., 13., 30.], true);
        let wanted = [
            Told(0),
            Turn(0),
            Told(1),
            Told(2),
            Turn(1),
            Told(3),
            Pending,
        ];
        assert_eq!(order, wanted);
        assert_eq!(placed(&[10.], &[], false), [Turn(0)]);
        assert_eq!(placed(&[], &[1.], false), [Told(0)]);
        assert_eq!(placed(&[], &[], false), []);
    }
}
