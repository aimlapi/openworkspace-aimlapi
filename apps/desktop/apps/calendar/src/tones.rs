//! What the color of an event becomes where the event is drawn: a light ground, the full color as the bar at its left,
//! and an ink of the same hue. A color is chosen to be seen, and words on it are hard to read: on a tint of it they are
//! not, and many events side by side stay calm.

use crate::model::color;
use gpui::{App, Hsla, Rgba};
use ows_ui::{
    Paints,
    look::{Look, over},
};

/// What WCAG asks of letters, with a little more, as they are small here.
const READ: f32 = 5.;

#[derive(Clone, Copy, Debug)]
pub struct Tone {
    pub bar: Hsla,
    pub ground: Hsla,
    pub ink: Hsla,
}

/// How a to-do is drawn: in a color of its own, whatever list it is in.
pub fn todo_color() -> Hsla {
    color("#4285f4")
}

/// The full color under white letters, for the one event whose card is open: a bright one is as much darker as they need.
pub fn full(color: Hsla) -> Tone {
    let ink = gpui::white();
    let steps = (0..=20).map(|step| over(gpui::black(), step as f32 / 20., color));
    let mut steps = steps.into_iter();
    let ground = steps.find(|ground| contrast(ink, *ground) >= READ);
    let ground = ground.unwrap_or(gpui::black());
    Tone {
        bar: ground,
        ground,
        ink,
    }
}

/// The tone of a color. What is `past` stands back.
pub fn tone(color: Hsla, past: bool, cx: &App) -> Tone {
    mixed(color, past, cx.paint().surface, cx.global::<Look>().dark)
}

fn mixed(color: Hsla, past: bool, surface: Hsla, dark: bool) -> Tone {
    let share = match (dark, past) {
        (false, false) => 0.16,
        (false, true) => 0.11,
        (true, false) => 0.3,
        (true, true) => 0.2,
    };
    let ground = over(color, share, surface);
    let to = if dark { gpui::white() } else { gpui::black() };
    // The hue is kept as far as it can be read: each step is a little nearer to black, or to white in the dark.
    let steps = (0..=20).map(|step| over(to, step as f32 / 20., color));
    let ink = steps
        .into_iter()
        .find(|ink| contrast(*ink, ground) >= READ)
        .unwrap_or(to);
    Tone {
        bar: if past {
            over(color, 0.7, surface)
        } else {
            color
        },
        ground,
        ink,
    }
}

/// How bright a color is to the eye, from 0 to 1, as WCAG 2 measures it.
pub fn bright(color: Hsla) -> f32 {
    let Rgba { r, g, b, .. } = color.into();
    let light = |part: f32| {
        if part <= 0.04045 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * light(r) + 0.7152 * light(g) + 0.0722 * light(b)
}
fn contrast(one: Hsla, two: Hsla) -> f32 {
    let (one, two) = (bright(one) + 0.05, bright(two) + 0.05);
    one.max(two) / one.min(two)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::COLORS;
    use ows_ui::{look::hsla, palette::PALETTES};

    #[test]
    fn every_color_can_be_read_on_its_own_tint() {
        let colors = COLORS.iter().map(|hex| color(hex));
        let far = ["#ffffff", "#000000", "#ffff00", "#0000ff"];
        let colors = colors.chain(far.iter().map(|hex| color(hex)));
        for color in colors.chain([todo_color()]) {
            for palette in &PALETTES {
                for (dark, past) in [(false, false), (false, true), (true, false), (true, true)] {
                    let surface = hsla(palette.colors(dark).surface);
                    let tone = mixed(color, past, surface, dark);
                    let read = contrast(tone.ink, tone.ground);
                    assert!(read >= 4.5, "{color:?} {dark} {past}: {read}");
                }
            }
        }
    }

    #[test]
    fn an_open_event_can_be_read_on_its_full_color() {
        for hex in COLORS {
            let tone = full(color(hex));
            let read = contrast(tone.ink, tone.ground);
            assert!(read >= 4.5, "{hex}: {read}");
        }
    }

    #[test]
    fn what_is_past_stands_back() {
        let surface = gpui::white();
        let (now, past) = (
            mixed(todo_color(), false, surface, false),
            mixed(todo_color(), true, surface, false),
        );
        assert!(contrast(past.ground, surface) < contrast(now.ground, surface));
        assert!(contrast(past.bar, surface) < contrast(now.bar, surface));
    }
}
