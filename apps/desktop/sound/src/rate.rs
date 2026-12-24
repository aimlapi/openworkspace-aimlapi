//! One rate made into another: the devices have theirs, a recording has 16,000 values a second.

use std::f32::consts::PI;

/// How many waves of the slower rate are looked at to each side of a value.
const REACH: u64 = 16;

/// Each value is a weighted sum of those around it (a sinc under a Hann window). What the slower rate cannot carry is
/// left out, or it would be heard as another tone.
pub struct Rate {
    /// Values of the one there are for `phases` values of the other.
    step: u64,
    phases: u64,
    reach: u64,
    /// For each place a value can have between two others, the weights of those around it.
    weights: Vec<f32>,
}

impl Rate {
    pub fn new(from: u32, to: u32) -> Self {
        let (from, to) = (u64::from(from.max(1)), u64::from(to.max(1)));
        let shared = shared(from, to);
        let (step, phases) = (from / shared, to / shared);
        // Of a wave of the faster rate, how much the slower one has.
        let part = (to as f32 / from as f32).min(1.);
        let reach = (REACH * from).div_ceil(from.min(to));
        let mut weights = Vec::with_capacity((phases * reach * 2) as usize);
        for phase in 0..phases {
            let between = phase as f32 / phases as f32;
            let weigh = |at: u64| {
                let away = at as f32 - (reach - 1) as f32 - between;
                let turn = away * part * PI;
                let wave = if turn.abs() < 1e-4 {
                    1.
                } else {
                    turn.sin() / turn
                };
                wave * (0.5 + 0.5 * (PI * (away / reach as f32).clamp(-1., 1.)).cos())
            };
            let all: Vec<f32> = (0..reach * 2).map(weigh).collect();
            // Together they are one: silence stays silence, and nothing gets louder.
            let sum: f32 = all.iter().sum();
            weights.extend(all.into_iter().map(|weight| weight / sum));
        }
        Self {
            step,
            phases,
            reach,
            weights,
        }
    }

    /// The value at `at` of the new rate, out of what `value` says is at a place of the old one.
    pub fn value(&self, at: u64, value: impl Fn(i64) -> f32) -> f32 {
        let (whole, phase) = (self.whole(at), at * self.step % self.phases);
        let long = (self.reach * 2) as usize;
        let weights = &self.weights[phase as usize * long..][..long];
        let first = whole as i64 - self.reach as i64 + 1;
        let weigh = |(at, weight): (i64, &f32)| value(first + at) * weight;
        (0..).zip(weights).map(weigh).sum()
    }
    /// The last place of the old rate before `at` of the new one.
    fn whole(&self, at: u64) -> u64 {
        at * self.step / self.phases
    }
    /// How many values of the new rate this many of the old one make.
    pub fn count(&self, count: u64) -> u64 {
        (count * self.phases).div_ceil(self.step)
    }
}

fn shared(one: u64, two: u64) -> u64 {
    if two == 0 {
        one
    } else {
        shared(two, one % two)
    }
}

/// What a device says piece by piece, at another rate.
pub struct Flow {
    rate: Rate,
    /// The values that are still looked at, the first of which was at `first`.
    held: Vec<f32>,
    first: u64,
    next: u64,
}
impl Flow {
    pub fn new(from: u32, to: u32) -> Self {
        Self {
            rate: Rate::new(from, to),
            held: vec![],
            first: 0,
            next: 0,
        }
    }

    pub fn take(&mut self, piece: impl Iterator<Item = f32>) -> Vec<i16> {
        self.held.extend(piece);
        let there = self.first + self.held.len() as u64;
        let mut made = vec![];
        while self.rate.whole(self.next) + self.rate.reach < there {
            // Before the first value there was nothing.
            let value = |at: i64| {
                let at = at - self.first as i64;
                usize::try_from(at).map_or(0., |at| self.held[at])
            };
            made.push(round(self.rate.value(self.next, value)));
            self.next += 1;
        }
        let looked_at = self.rate.whole(self.next).saturating_sub(self.rate.reach);
        let over = looked_at
            .saturating_sub(self.first)
            .min(self.held.len() as u64);
        self.held.drain(..over as usize);
        self.first += over;
        made
    }
}

fn round(value: f32) -> i16 {
    (value * 32_768.).round().clamp(-32_768., 32_767.) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hertz: f32, rate: u32, count: u32) -> Vec<f32> {
        let at = |at: u32| (at as f32 * hertz / rate as f32).fract();
        (0..count)
            .map(|it| (at(it) * 2. * PI).sin() * 0.5)
            .collect()
    }
    fn loud(values: &[i16]) -> f32 {
        let squares = values.iter().map(|it| (f32::from(*it) / 32_768.).powi(2));
        (squares.sum::<f32>() / values.len() as f32).sqrt()
    }

    #[test]
    fn a_microphone_of_any_rate_is_heard_as_it_is() {
        for rate in [8_000, 16_000, 24_000, 44_100, 48_000, 96_000] {
            let mut flow = Flow::new(rate, 16_000);
            // In pieces as uneven as a system gives them.
            let said = tone(1_000., rate, rate);
            let mut heard = vec![];
            for (piece, long) in said.chunks(471).zip([1, 471, 30].into_iter().cycle()) {
                let (one, two) = piece.split_at(long.min(piece.len()));
                heard.extend(flow.take(one.iter().copied()));
                heard.extend(flow.take(two.iter().copied()));
            }
            // The last values wait for what would come after them.
            assert!(
                (15_960..=16_000).contains(&heard.len()),
                "{rate}: {}",
                heard.len()
            );
            let expected = tone(1_000., 16_000, 16_000);
            for (at, (heard, expected)) in heard.iter().zip(&expected).enumerate().skip(100) {
                let away = (f32::from(*heard) / 32_768. - expected).abs();
                assert!(away < 0.01, "{rate} at {at}: {away}");
            }
            assert!(
                flow.held.len() < 471 + 2 * 96 * 2,
                "what was said is not kept"
            );
        }
    }

    #[test]
    fn what_the_slower_rate_cannot_carry_is_silent() {
        let heard = Flow::new(48_000, 16_000).take(tone(11_000., 48_000, 48_000).into_iter());
        assert!(loud(&heard[100..]) < 0.005, "{}", loud(&heard[100..]));
    }

    #[test]
    fn a_recording_is_played_at_the_speaker_s_rate() {
        let recorded = tone(440., 16_000, 16_000);
        for to in [16_000, 44_100, 48_000] {
            let rate = Rate::new(16_000, to);
            assert_eq!(rate.count(16_000), u64::from(to));
            let expected = tone(440., to, to);
            let value = |at: i64| {
                let at = usize::try_from(at).ok();
                at.and_then(|at| recorded.get(at)).copied().unwrap_or(0.)
            };
            for at in 200..u64::from(to) - 200 {
                let away = (rate.value(at, value) - expected[at as usize]).abs();
                assert!(away < 0.01, "{to} at {at}: {away}");
            }
        }
    }
}
