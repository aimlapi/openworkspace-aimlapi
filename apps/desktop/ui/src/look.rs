//! The packs' colors on the components' roles (decision 0138, item 6).

use crate::palette::{Colors, PALETTES, Paint, Palette};
use gpui::{Anchor, App, Global, Hsla, WindowAppearance, px, rgba};
use gpui_component::{Theme, ThemeMode};

/// The palette in use, and light or dark.
#[derive(Clone, Copy)]
pub struct Look {
    pub palette: &'static Palette,
    pub dark: bool,
}
impl Global for Look {}

struct Painted(Paint);
impl Global for Painted {}

/// The colors in use, by role, wherever there is an `App`. Nothing else names a color.
pub trait Paints {
    fn paint(&self) -> Paint;
}
impl Paints for App {
    fn paint(&self) -> Paint {
        self.global::<Painted>().0
    }
}

/// What the packs do not name, and is made of what they do.
impl Paint {
    /// The line around a field. The page draws it in `outline`; on a native window that reads as black, so it is taken
    /// back to what still stands out from the surface as WCAG asks of a control, 3 to 1.
    pub fn line(&self) -> Hsla {
        over(self.outline, 0.8, self.surface)
    }
    /// The line around a button, whose words say already that it is one: lighter, so that a row of them stays quiet.
    pub fn soft_line(&self) -> Hsla {
        over(self.outline, 0.4, self.surface)
    }
    /// The surface of what lies over others: a menu, a card on a page of its own color.
    pub fn raised(&self) -> Hsla {
        self.card
    }
}
/// `color` at `share` over an opaque `ground`, as one opaque color.
pub fn over(color: Hsla, share: f32, ground: Hsla) -> Hsla {
    let (color, ground) = (color.to_rgb(), ground.to_rgb());
    let share = share * color.a;
    let mix = |color: f32, ground: f32| color * share + ground * (1. - share);
    gpui::Rgba {
        r: mix(color.r, ground.r),
        g: mix(color.g, ground.g),
        b: mix(color.b, ground.b),
        a: 1.,
    }
    .into()
}

/// WCAG 2's contrast of two opaque colors: 1 where they are the same, 21 for black on white.
pub fn contrast(one: Hsla, two: Hsla) -> f32 {
    let light = |color: Hsla| {
        let color = color.to_rgb();
        let part = |part: f32| match part <= 0.040_45 {
            true => part / 12.92,
            false => ((part + 0.055) / 1.055).powf(2.4),
        };
        0.2126 * part(color.r) + 0.7152 * part(color.g) + 0.0722 * part(color.b)
    };
    let (one, two) = (light(one), light(two));
    (one.max(two) + 0.05) / (one.min(two) + 0.05)
}

/// The ground and the letter of somebody without a picture, out of a color of theirs. Pale, with the letter in the
/// color: a column of full colors would be louder than what stands beside it.
pub fn of_person(color: u32, dark: bool) -> (Hsla, Hsla) {
    let color = hsla(color);
    match dark {
        true => (
            over(color, 0.5, gpui::black()),
            over(gpui::white(), 0.78, color),
        ),
        false => (
            over(color, 0.16, gpui::white()),
            over(color, 0.88, gpui::black()),
        ),
    }
}
pub fn hsla(color: u32) -> Hsla {
    rgba(color).into()
}

impl Look {
    /// A palette by its id, or the first where there is none of that name.
    pub fn new(palette: &str, dark: bool) -> Self {
        let palette = PALETTES.iter().find(|known| known.id == palette);
        Self {
            palette: palette.unwrap_or(&PALETTES[0]),
            dark,
        }
    }

    /// The first palette, light or dark as the system is.
    pub fn of_system(appearance: WindowAppearance) -> Self {
        let dark = matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        Self {
            palette: &PALETTES[0],
            dark,
        }
    }

    /// `slack.plum:dark`, as the start's `--look` gives it.
    pub fn parse(look: &str) -> Option<Self> {
        let (id, mode) = look.split_once(':')?;
        let dark = match mode {
            "light" => false,
            "dark" => true,
            _ => return None,
        };
        Some(Self {
            palette: PALETTES.iter().find(|palette| palette.id == id)?,
            dark,
        })
    }

    pub fn colors(&self) -> &'static Colors {
        self.palette.colors(self.dark)
    }

    pub fn apply(self, cx: &mut App) {
        Theme::change(
            if self.dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            None,
            cx,
        );
        let colors = self.colors();
        let paint = Paint::from(colors);
        Theme::update(cx, |theme| {
            let mut tokens = theme.semantic_tokens();
            let roles = &mut tokens.colors;
            roles.background = hsla(colors.surface);
            roles.foreground = hsla(colors.on_surface);
            roles.surface = paint.raised();
            roles.surface_foreground = hsla(colors.on_surface);
            roles.primary = hsla(colors.primary);
            roles.primary_foreground = hsla(colors.on_primary);
            roles.secondary = hsla(colors.surface_hover);
            roles.secondary_foreground = hsla(colors.on_surface);
            roles.muted = hsla(colors.surface_hover);
            roles.muted_foreground = hsla(colors.on_surface_variant);
            roles.accent = hsla(colors.state_hover);
            roles.accent_foreground = hsla(colors.on_surface);
            roles.destructive = hsla(colors.error);
            roles.border = hsla(colors.outline_variant);
            // Buttons and what looks like them. A field has a line of its own: `parts::input`.
            roles.input = paint.soft_line();
            roles.ring = hsla(colors.focus_ring);
            theme.apply_semantic_tokens(&tokens);
            // The primary button has roles of its own beside the shared ones.
            theme.button_primary = hsla(colors.primary);
            theme.button_primary_hover = hsla(colors.primary).opacity(0.92);
            theme.button_primary_active = hsla(colors.primary).opacity(0.86);
            theme.button_primary_foreground = hsla(colors.on_primary);
            // A button of no variant is the page's outlined one: a line around the surface, and a row's color under the
            // pointer. The components' own `outline()` mixes these from the line's color, which is far too dark: no
            // button of ours asks for it.
            theme.button = hsla(colors.surface);
            theme.button_foreground = hsla(colors.on_surface);
            // What destroys is filled, as on the page: the components' pale one looks as if it could not be pressed.
            theme.button_danger = hsla(colors.error);
            theme.button_danger_hover = hsla(colors.error).opacity(0.92);
            theme.button_danger_active = hsla(colors.error).opacity(0.86);
            theme.button_danger_foreground = hsla(colors.on_error);
            theme.link = hsla(colors.primary);
            theme.link_hover = hsla(colors.primary);
            theme.link_active = hsla(colors.primary);
            theme.caret = hsla(colors.primary);
            theme.button_hover = over(paint.state_hover, 1., paint.surface);
            theme.button_active = over(paint.state_active, 1., paint.surface);
            // A field shows its focus once: by its border (docs/ui/frontend-standards.md).
            theme.focus_ring = false;
            // The components measure in this size, and the pack's controls and letters fit theirs at 16: the client's
            // own text is 14, and the shell says so.
            theme.font_size = px(16.);
            theme.radius = px(6.);
            theme.radius_lg = px(12.);
            theme.switch = over(paint.on_surface, 0.3, paint.surface);
            theme.switch_thumb = gpui::white();
            // It shows while something scrolls, over what is read: seen, and not the darkest mark there.
            theme.scrollbar_thumb = paint.on_surface.opacity(0.22);
            theme.scrollbar_thumb_hover = paint.on_surface.opacity(0.42);
            theme.skeleton = paint.surface_container_highest;
            theme.overlay = paint.scrim;
            // What was done is said at the foot of the side, as on the page: over the content's head it would cover its
            // buttons, and at the right of its foot the one that sends what is being written. It leaves the rail free.
            theme.notification.placement = Anchor::BottomLeft;
            theme.notification.margins.left = px(70. + 16.);
            // A new notification comes up under the bell, and under the head whose buttons it would lie on.
            theme.notification.margins.top = px(40. + 49. + 8.);
            theme.selection = hsla(colors.primary).opacity(0.22);
        });
        cx.set_global(self);
        cx.set_global(Painted(paint));
        cx.refresh_windows();
    }
}
