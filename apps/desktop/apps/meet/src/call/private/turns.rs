//! What a person says at their microphone, one turn after the other, and which of it is said to their agent.

use ows_calls::engine::HEARD;
use std::collections::VecDeque;

/// From this level on it is a voice, and this much silence after it ends a turn. Both are the page's.
const VOICE: f32 = 0.018;
const SILENCE: usize = 2 * HEARD as usize;
/// The level is measured over a tenth of a second.
const PIECE: usize = HEARD as usize / 10;
/// This much from before the voice is kept: a word begins quietly.
const BEFORE: usize = 5;

#[derive(Debug, PartialEq, Eq)]
pub enum Said {
    /// Somebody begins to speak.
    Began,
    /// They have ended, and this is what they said.
    Turn(Vec<i16>),
    /// They spoke longer than the workspace turns into text at once.
    TooLong,
}

pub struct Turns {
    /// Samples of a piece that is not whole yet.
    rest: Vec<i16>,
    before: VecDeque<Vec<i16>>,
    turn: Option<Vec<i16>>,
    quiet: usize,
    most: usize,
}

impl Turns {
    /// `most` is how many seconds a turn may have.
    pub fn new(most: usize) -> Self {
        Self {
            rest: vec![],
            before: VecDeque::new(),
            turn: None,
            quiet: 0,
            most: most.max(1) * HEARD as usize,
        }
    }

    pub fn add(&mut self, samples: &[i16]) -> Vec<Said> {
        self.rest.extend(samples);
        let mut said = vec![];
        while self.rest.len() >= PIECE {
            let next = self.rest.split_off(PIECE);
            let piece = std::mem::replace(&mut self.rest, next);
            said.extend(self.piece(piece));
        }
        said
    }

    fn piece(&mut self, piece: Vec<i16>) -> Option<Said> {
        let voice = level(&piece) > VOICE;
        let Some(turn) = &mut self.turn else {
            self.before.push_back(piece);
            if voice {
                self.turn = Some(self.before.drain(..).flatten().collect());
                self.quiet = 0;
                return Some(Said::Began);
            }
            if self.before.len() > BEFORE {
                self.before.pop_front();
            }
            return None;
        };
        self.quiet = if voice { 0 } else { self.quiet + piece.len() };
        turn.extend(piece);
        if self.quiet >= SILENCE {
            return self.turn.take().map(Said::Turn);
        }
        let long = turn.len() >= self.most;
        long.then(|| {
            self.turn = None;
            Said::TooLong
        })
    }
}

fn level(samples: &[i16]) -> f32 {
    let squares = samples.iter().map(|it| (f32::from(*it) / 32_768.).powi(2));
    (squares.sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

/// What is said to somebody of this name, where a sentence or a part of one begins with it: `addressedTask` of
/// `platform/core/src/wake-name.ts`. Empty where only the name was said.
pub fn addressed(name: &str, said: &str) -> Option<String> {
    let (name, said) = (letters(name.trim()), letters(said.trim()));
    if name.is_empty() {
        return None;
    }
    let begins = |at: &usize| *at == 0 || CLAUSES.contains(&said[at - 1]);
    let after = (0..said.len()).filter(begins).find_map(|at| {
        let at = at + spaces(&said[at..]);
        after_name(&name, &said, at + greeting(&said[at..]))
            .or_else(|| after_name(&name, &said, at))
    })?;
    let rest = &said[after..];
    let mark =
        |it: &char| it.is_whitespace() || *it == ':' || *it == '\u{ff1a}' || CLAUSES.contains(it);
    let marks = rest.iter().take_while(|it| mark(it)).count();
    // Chinese is written without a space between the name and "please" or "help me".
    let joined = [
        "\u{8bf7}",
        "\u{8acb}",
        "\u{5e2e}\u{6211}",
        "\u{5e6b}\u{6211}",
    ];
    let rest: String = rest[marks..].iter().collect();
    let asks = joined.iter().any(|word| rest.starts_with(word));
    (marks > 0 || rest.is_empty() || asks).then(|| rest.trim().to_owned())
}

/// What parts of a sentence end with.
const CLAUSES: [char; 14] = [
    ',', ';', '.', '!', '?', '\u{60c}', '\u{61b}', '\u{61f}', '\u{3001}', '\u{3002}', '\u{ff0c}',
    '\u{ff01}', '\u{ff1f}', '\u{ff1b}',
];

fn letters(text: &str) -> Vec<char> {
    text.chars().collect()
}
fn spaces(text: &[char]) -> usize {
    text.iter().take_while(|it| it.is_whitespace()).count()
}

/// How long a "hey" is at the beginning, with what follows it.
fn greeting(text: &[char]) -> usize {
    let words = ["hey", "hi", "okay", "ok"];
    let word = words.iter().find_map(|word| {
        let long = word.len();
        let same = text
            .get(..long)?
            .iter()
            .collect::<String>()
            .eq_ignore_ascii_case(word);
        let gap = text[long..]
            .iter()
            .take_while(|it| it.is_whitespace() || **it == ',');
        let gap = gap.count();
        (same && gap > 0).then_some(long + gap)
    });
    word.unwrap_or(0)
}

/// Where the text goes on behind the name, if the name stands at `at`.
fn after_name(name: &[char], said: &[char], at: usize) -> Option<usize> {
    let there = said.get(at..at + name.len())?;
    let same = |one: &char, other: &char| one.to_lowercase().eq(other.to_lowercase());
    let all = there.iter().zip(name).all(|(one, other)| same(one, other));
    all.then_some(at + name.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(tenths: usize) -> Vec<i16> {
        (0..tenths * PIECE)
            .map(|at| if at % 20 < 10 { 3_000 } else { -3_000 })
            .collect()
    }
    fn silence(tenths: usize) -> Vec<i16> {
        vec![0; tenths * PIECE]
    }

    #[test]
    fn a_turn_ends_after_two_seconds_of_silence() {
        let mut turns = Turns::new(60);
        assert_eq!(turns.add(&silence(30)), []);
        assert_eq!(turns.add(&tone(10)), [Said::Began]);
        assert_eq!(turns.add(&silence(19)), []);
        // A pause in between belongs to it.
        assert_eq!(turns.add(&tone(5)), []);
        let said = turns.add(&silence(20));
        let [Said::Turn(turn)] = &said[..] else {
            panic!("{}", said.len())
        };
        assert_eq!(turn.len(), (5 + 10 + 19 + 5 + 20) * PIECE);
        assert_eq!(turns.add(&silence(40)), []);
        assert_eq!(turns.add(&tone(1)), [Said::Began]);
    }

    #[test]
    fn who_never_pauses_speaks_too_long() {
        let mut turns = Turns::new(2);
        assert_eq!(turns.add(&tone(20)), [Said::Began, Said::TooLong]);
        assert_eq!(turns.add(&silence(40)), []);
    }

    /// The cases of `platform/core/src/wake-name.test.ts`.
    #[test]
    fn a_direct_address_begins_a_part_of_a_sentence() {
        let to = |said| addressed("Mochi", said);
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(
            to("Mochi, what is on the agenda?"),
            some("what is on the agenda?")
        );
        assert_eq!(
            to("Hey Mochi, summarize the Q3 plan."),
            some("summarize the Q3 plan.")
        );
        assert_eq!(to("OK Mochi: mute Bob"), some("mute Bob"));
        assert_eq!(
            to("Good point. Mochi, can you help?"),
            some("can you help?")
        );
        assert_eq!(to("mochi summarize this"), some("summarize this"));
        assert_eq!(to("Mochi"), some(""));
        assert_eq!(to("Hey Mochi."), some(""));
        assert_eq!(to("I told Mochi about it yesterday."), None);
        assert_eq!(to("Mochis are delicious."), None);
        assert_eq!(to("Mochi's note is ready."), None);
        assert_eq!(addressed("", "Hello everyone"), None);
        assert_eq!(addressed("A.B", "AxB open the slides"), None);
        assert_eq!(
            addressed("A.B", "A.B, open the slides"),
            some("open the slides")
        );
        let name = "\u{5c0f}\u{5b87}";
        let note = "\u{5e2e}\u{6211}\u{8bb0}\u{5f55}\u{4e00}\u{4e0b}";
        assert_eq!(
            addressed(name, &format!("{name}\u{ff0c}{note}")),
            some(note)
        );
        let answer = "\u{8bf7}\u{56de}\u{7b54}\u{8fd9}\u{4e2a}\u{95ee}\u{9898}";
        assert_eq!(addressed(name, &format!("{name}{answer}")), some(answer));
        let about = format!(
            "\u{90a3}\u{662f}{name}\u{6628}\u{5929}\u{53d1}\u{7684}\u{6587}\u{4ef6}\u{3002}"
        );
        assert_eq!(addressed(name, &about), None);
    }
}
