//! The app theme: a calm, system-like look in the spirit of macOS. Neutral
//! greys, one blue accent, small radii and hairline borders. A dark and a light
//! variant; the mode follows the system.

use iced::overlay::menu;
use iced::theme::{Mode, Palette, palette};
use iced::widget::{
    button, checkbox, container, pick_list, progress_bar, scrollable, svg, text, text_editor,
    text_input,
};
use std::sync::atomic::{AtomicBool, Ordering};

use iced::{Background, Border, Color, Shadow, Theme, Vector};

const NIGHT: Palette = Palette {
    background: Color::from_rgb8(0x1C, 0x1C, 0x1E),
    text: Color::from_rgb8(0xF5, 0xF5, 0xF7),
    primary: Color::from_rgb8(0x0A, 0x84, 0xFF),
    success: Color::from_rgb8(0x30, 0xD1, 0x58),
    warning: Color::from_rgb8(0xFF, 0x9F, 0x0A),
    danger: Color::from_rgb8(0xFF, 0x45, 0x3A),
};

const DAY: Palette = Palette {
    background: Color::from_rgb8(0xF2, 0xF2, 0xF7),
    text: Color::from_rgb8(0x1C, 0x1C, 0x1E),
    primary: Color::from_rgb8(0x00, 0x7A, 0xFF),
    success: Color::from_rgb8(0x34, 0xC7, 0x59),
    warning: Color::from_rgb8(0xFF, 0x95, 0x00),
    danger: Color::from_rgb8(0xFF, 0x3B, 0x30),
};

/// Buttons and fields.
pub const RADIUS: f32 = 6.0;
/// Panels.
pub const CARD_RADIUS: f32 = 10.0;
const TRACK_RADIUS: f32 = 12.0;
const THUMB_RADIUS: f32 = 9.0;

// The crop frame lies over a picture, so it is the same in both modes.
pub const CROP_DIM: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.55);
pub const CROP_LINE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.7);
pub const CROP_THIRDS: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.4);
pub const CROP_HANDLE: Color = Color::WHITE;

pub fn app(mode: Mode) -> Theme {
    match mode {
        Mode::Light => Theme::custom("Soft Day", DAY),
        Mode::Dark | Mode::None => Theme::custom("Soft Night", NIGHT),
    }
}

/// The colors the widgets share, worked out from the theme's palette.
struct Tone {
    dark: bool,
    text: Color,
    muted: Color,
    accent: Color,
    success: Color,
    danger: Color,
    /// Panels.
    glass: Color,
    /// Hover washes and quiet fills.
    glass_strong: Color,
    border: Color,
    field: Color,
    field_border: Color,
    menu: Color,
    /// Secondary buttons at rest, hovered and pressed.
    btn: Color,
    btn_hover: Color,
    btn_press: Color,
}

fn white(alpha: f32) -> Color {
    Color::from_rgba(1.0, 1.0, 1.0, alpha)
}

fn black(alpha: f32) -> Color {
    Color::from_rgba(0.0, 0.0, 0.0, alpha)
}

fn mix(a: Color, b: Color, amount: f32) -> Color {
    Color::from_rgba(
        a.r + (b.r - a.r) * amount,
        a.g + (b.g - a.g) * amount,
        a.b + (b.b - a.b) * amount,
        a.a + (b.a - a.a) * amount,
    )
}

fn tone(theme: &Theme) -> Tone {
    let p = theme.palette();
    let dark = palette::is_dark(p.background);
    let common = |muted| Tone {
        dark,
        text: p.text,
        muted,
        accent: p.primary,
        success: p.success,
        danger: p.danger,
        glass: Color::TRANSPARENT,
        glass_strong: Color::TRANSPARENT,
        border: Color::TRANSPARENT,
        field: Color::TRANSPARENT,
        field_border: Color::TRANSPARENT,
        menu: Color::TRANSPARENT,
        btn: Color::TRANSPARENT,
        btn_hover: Color::TRANSPARENT,
        btn_press: Color::TRANSPARENT,
    };
    if dark {
        Tone {
            glass: white(0.06),
            glass_strong: white(0.10),
            border: white(0.08),
            field: p.background,
            field_border: white(0.10),
            menu: Color::from_rgb8(0x2C, 0x2C, 0x2E),
            btn: white(0.10),
            btn_hover: white(0.16),
            btn_press: white(0.07),
            ..common(mix(p.text, p.background, 0.45))
        }
    } else {
        Tone {
            glass: white(0.7),
            glass_strong: black(0.06),
            border: black(0.10),
            field: Color::WHITE,
            field_border: black(0.14),
            menu: Color::WHITE,
            btn: Color::WHITE,
            btn_hover: Color::from_rgb8(0xF5, 0xF5, 0xF5),
            btn_press: Color::from_rgb8(0xE9, 0xE9, 0xEC),
            ..common(mix(p.text, p.background, 0.4))
        }
    }
}

/// The accent fill; `lift` brightens it (darkens when negative), `fade` makes
/// it see-through.
fn accent(t: &Tone, lift: f32, fade: f32) -> Background {
    let lifted = if lift >= 0.0 {
        mix(t.accent, Color::WHITE, lift)
    } else {
        mix(t.accent, Color::BLACK, -lift)
    };
    Background::Color(lifted.scale_alpha(fade))
}

fn rounded(color: Color, width: f32, radius: f32) -> Border {
    Border {
        color,
        width,
        radius: radius.into(),
    }
}

// Containers

/// The window background.
pub fn backdrop(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(theme.palette().background)),
        text_color: Some(theme.palette().text),
        ..container::Style::default()
    }
}

/// A panel.
pub fn card(theme: &Theme) -> container::Style {
    let t = tone(theme);
    container::Style {
        background: Some(Background::Color(t.glass)),
        border: rounded(t.border, 1.0, CARD_RADIUS),
        shadow: if t.dark {
            Shadow::default()
        } else {
            Shadow {
                color: black(0.06),
                offset: Vector::new(0.0, 1.0),
                blur_radius: 3.0,
            }
        },
        ..container::Style::default()
    }
}

/// A window over the app: opaque, so what is behind it does not show through.
pub fn dialog(theme: &Theme) -> container::Style {
    let t = tone(theme);
    container::Style {
        background: Some(Background::Color(t.menu)),
        border: rounded(t.border, 1.0, CARD_RADIUS),
        shadow: Shadow {
            color: black(0.35),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        ..container::Style::default()
    }
}

/// The dark mat under a picture that is being cropped; the white frame marks
/// show against it in both modes.
pub fn matte(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(black(0.88))),
        border: rounded(Color::TRANSPARENT, 0.0, 8.0),
        ..container::Style::default()
    }
}

/// The groove the segmented control slides in.
pub fn track(theme: &Theme) -> container::Style {
    let t = tone(theme);
    container::Style {
        background: Some(Background::Color(t.field)),
        border: rounded(t.border, 1.0, TRACK_RADIUS),
        ..container::Style::default()
    }
}

/// The sliding thumb of the segmented control: tinted with the accent and
/// outlined by a thin accent line.
pub fn thumb(theme: &Theme) -> container::Style {
    let t = tone(theme);
    container::Style {
        background: Some(Background::Color(t.accent.scale_alpha(0.22))),
        border: rounded(t.accent.scale_alpha(0.7), 1.0, THUMB_RADIUS),
        ..container::Style::default()
    }
}

/// Dims the app behind a window.
pub fn scrim(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(black(0.5))),
        ..container::Style::default()
    }
}

/// A quiet panel inside a card.
pub fn inset(theme: &Theme) -> container::Style {
    let t = tone(theme);
    container::Style {
        background: Some(Background::Color(t.glass)),
        border: rounded(t.border, 1.0, 8.0),
        ..container::Style::default()
    }
}

/// Stands in for a missing cover.
pub fn placeholder(theme: &Theme) -> container::Style {
    let t = tone(theme);
    container::Style {
        background: Some(Background::Color(t.glass_strong)),
        border: rounded(t.border, 1.0, RADIUS),
        text_color: Some(t.muted),
        ..container::Style::default()
    }
}

// Text

pub fn muted(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(tone(theme).muted),
    }
}

/// The muted colour at `alpha`, for text that fades in.
pub fn muted_faded(alpha: f32) -> impl Fn(&Theme) -> text::Style {
    move |theme| text::Style {
        color: Some(tone(theme).muted.scale_alpha(alpha)),
    }
}

/// The normal text colour at `alpha`, for text that fades in.
pub fn text_faded(alpha: f32) -> impl Fn(&Theme) -> text::Style {
    move |theme| text::Style {
        color: Some(tone(theme).text.scale_alpha(alpha)),
    }
}

pub fn highlight(theme: &Theme) -> text::Style {
    let t = tone(theme);
    text::Style {
        color: Some(if t.dark {
            mix(t.accent, Color::WHITE, 0.3)
        } else {
            t.accent
        }),
    }
}

pub fn success(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(tone(theme).success),
    }
}

pub fn danger_text(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(tone(theme).danger),
    }
}

// Buttons

fn button_base(radius: f32) -> button::Style {
    button::Style {
        background: None,
        text_color: Color::WHITE,
        border: rounded(Color::TRANSPARENT, 0.0, radius),
        shadow: Shadow::default(),
        snap: false,
    }
}

pub fn primary(theme: &Theme, status: button::Status) -> button::Style {
    let t = tone(theme);
    let (lift, fade) = match status {
        button::Status::Active => (0.0, 1.0),
        button::Status::Hovered => (0.10, 1.0),
        button::Status::Pressed => (-0.12, 1.0),
        button::Status::Disabled => (0.0, 0.4),
    };
    button::Style {
        background: Some(accent(&t, lift, fade)),
        text_color: Color::WHITE.scale_alpha(fade.max(0.6)),
        ..button_base(RADIUS)
    }
}

/// The secondary button: a quiet fill with a hairline.
pub fn glass(theme: &Theme, status: button::Status) -> button::Style {
    let t = tone(theme);
    let (fill, line) = match status {
        button::Status::Active => (t.btn, t.border),
        button::Status::Hovered => (t.btn_hover, t.field_border),
        button::Status::Pressed => (t.btn_press, t.field_border),
        button::Status::Disabled => (Color::TRANSPARENT, t.border),
    };
    button::Style {
        background: Some(Background::Color(fill)),
        text_color: if status == button::Status::Disabled {
            t.muted.scale_alpha(0.6)
        } else {
            t.text
        },
        border: rounded(line, 1.0, RADIUS),
        ..button_base(RADIUS)
    }
}

pub fn danger(theme: &Theme, status: button::Status) -> button::Style {
    let t = tone(theme);
    let alpha = match status {
        button::Status::Hovered => 0.3,
        button::Status::Pressed => 0.4,
        _ => 0.16,
    };
    button::Style {
        background: Some(Background::Color(t.danger.scale_alpha(alpha))),
        text_color: if t.dark {
            mix(t.danger, Color::WHITE, 0.4)
        } else {
            t.danger
        },
        border: rounded(t.danger.scale_alpha(0.5), 1.0, RADIUS),
        ..button_base(RADIUS)
    }
}

/// Barely there until hovered, for small actions like removing a row.
pub fn ghost(theme: &Theme, status: button::Status) -> button::Style {
    let t = tone(theme);
    let fill = match status {
        button::Status::Hovered | button::Status::Pressed => t.glass_strong,
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(Background::Color(fill)),
        text_color: if status == button::Status::Disabled {
            t.muted.scale_alpha(0.4)
        } else {
            t.muted
        },
        ..button_base(RADIUS)
    }
}

/// A row of the track list.
/// `hover` is how far the cursor's highlight has faded in, 0 to 1 (a button's
/// own status has no fade).
pub fn row_item(selected: bool, hover: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let t = tone(theme);
        let pressed = matches!(status, button::Status::Pressed);
        let fill = if selected {
            t.accent.scale_alpha(if t.dark { 0.28 } else { 0.16 })
        } else {
            t.glass_strong
                .scale_alpha(if pressed { 1.0 } else { hover })
        };
        button::Style {
            background: Some(Background::Color(fill)),
            text_color: t.text,
            ..button_base(8.0)
        }
    }
}

/// One choice of the segmented control; the active one is the thumb: tinted
/// with the accent and outlined by a thin accent line.
/// A card of a choice: the chosen one has a tinted ground and a frame.
pub fn choice(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let t = tone(theme);
        let (fill, border) = if selected {
            (t.accent.scale_alpha(0.22), rounded(t.accent, 2.0, RADIUS))
        } else {
            let fill = match status {
                button::Status::Hovered | button::Status::Pressed => t.glass_strong,
                _ => Color::TRANSPARENT,
            };
            (fill, rounded(Color::TRANSPARENT, 2.0, RADIUS))
        };
        button::Style {
            background: Some(Background::Color(fill)),
            text_color: t.text,
            border,
            ..button_base(RADIUS)
        }
    }
}

/// A small solid tag on a picture.
pub fn badge(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(tone(theme).accent)),
        text_color: Some(Color::WHITE),
        border: rounded(Color::TRANSPARENT, 0.0, 9.0),
        ..container::Style::default()
    }
}

pub fn segment(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let t = tone(theme);
        // The thumb itself is a separate layer that slides (see `thumb`).
        if active {
            return button::Style {
                text_color: segment_ink(&t, true),
                ..button_base(THUMB_RADIUS)
            };
        }
        let fill = match status {
            button::Status::Hovered | button::Status::Pressed => t.glass_strong,
            _ => Color::TRANSPARENT,
        };
        button::Style {
            background: Some(Background::Color(fill)),
            text_color: segment_ink(&t, false),
            ..button_base(THUMB_RADIUS)
        }
    }
}

fn segment_ink(t: &Tone, active: bool) -> Color {
    match (active, t.dark) {
        (false, _) => t.muted,
        (true, true) => mix(t.accent, Color::WHITE, 0.35),
        (true, false) => t.accent,
    }
}

/// An icon next to a segment label, in the label's colour.
/// An icon on a plain button, in the text colour.
pub fn icon(theme: &Theme, _: svg::Status) -> svg::Style {
    svg::Style {
        color: Some(tone(theme).text),
    }
}

pub fn segment_icon(active: bool) -> impl Fn(&Theme, svg::Status) -> svg::Style {
    move |theme, _| svg::Style {
        color: Some(segment_ink(&tone(theme), active)),
    }
}

// Inputs

pub fn input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let t = tone(theme);
    let (line, width) = match status {
        text_input::Status::Active | text_input::Status::Disabled => (t.field_border, 1.0),
        text_input::Status::Hovered => (mix(t.field_border, t.accent, 0.5), 1.0),
        text_input::Status::Focused { .. } => (t.accent, 1.5),
    };
    let disabled = status == text_input::Status::Disabled;
    text_input::Style {
        background: Background::Color(if disabled { t.glass } else { t.field }),
        border: rounded(line, width, RADIUS),
        icon: t.muted,
        placeholder: t.muted.scale_alpha(0.8),
        value: if disabled { t.muted } else { t.text },
        selection: t.accent.scale_alpha(0.4),
    }
}

pub fn editor(theme: &Theme, status: text_editor::Status) -> text_editor::Style {
    let t = tone(theme);
    let (line, width) = match status {
        text_editor::Status::Active | text_editor::Status::Disabled => (t.field_border, 1.0),
        text_editor::Status::Hovered => (mix(t.field_border, t.accent, 0.5), 1.0),
        text_editor::Status::Focused { .. } => (t.accent, 1.5),
    };
    let disabled = status == text_editor::Status::Disabled;
    text_editor::Style {
        background: Background::Color(if disabled { t.glass } else { t.field }),
        border: rounded(line, width, RADIUS),
        placeholder: t.muted.scale_alpha(0.8),
        value: if disabled { t.muted } else { t.text },
        selection: t.accent.scale_alpha(0.4),
    }
}

pub fn pick(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let t = tone(theme);
    let line = match status {
        pick_list::Status::Active => t.field_border,
        pick_list::Status::Hovered | pick_list::Status::Opened { .. } => t.accent,
    };
    pick_list::Style {
        text_color: t.text,
        placeholder_color: t.muted,
        handle_color: t.muted,
        background: Background::Color(t.field),
        border: rounded(line, 1.0, RADIUS),
    }
}

/// The CPU renderer of iced (`tiny-skia`) paints the shadow of a dropdown menu
/// over the menu itself and over what is under it, so there the menu has none.
static FLAT_MENU: AtomicBool = AtomicBool::new(false);

pub fn flat_menu(flat: bool) {
    FLAT_MENU.store(flat, Ordering::Relaxed);
}

pub fn menu(theme: &Theme) -> menu::Style {
    let t = tone(theme);
    menu::Style {
        background: Background::Color(t.menu),
        border: rounded(t.field_border, 1.0, RADIUS),
        text_color: t.text,
        selected_text_color: Color::WHITE,
        selected_background: accent(&t, 0.0, 1.0),
        shadow: if FLAT_MENU.load(Ordering::Relaxed) {
            Shadow::default()
        } else {
            Shadow {
                color: black(0.35),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 18.0,
            }
        },
    }
}

pub fn check(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let t = tone(theme);
    let (checked, hovered, disabled) = match status {
        checkbox::Status::Active { is_checked } => (is_checked, false, false),
        checkbox::Status::Hovered { is_checked } => (is_checked, true, false),
        checkbox::Status::Disabled { is_checked } => (is_checked, false, true),
    };
    let fade = if disabled { 0.45 } else { 1.0 };
    checkbox::Style {
        background: if checked {
            accent(&t, 0.0, fade)
        } else {
            Background::Color(t.field)
        },
        icon_color: Color::WHITE.scale_alpha(fade),
        border: rounded(
            match (checked, hovered) {
                (true, _) => Color::TRANSPARENT,
                (false, true) => t.accent,
                (false, false) => t.field_border,
            },
            1.0,
            4.0,
        ),
        text_color: Some(t.text.scale_alpha(fade)),
    }
}

/// The scrollbar shows only while the cursor is over the pane or it is dragged.
pub fn scroll(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let t = tone(theme);
    let mut style = scrollable::default(theme, status);
    let shown = !matches!(status, scrollable::Status::Active { .. });
    for rail in [&mut style.vertical_rail, &mut style.horizontal_rail] {
        rail.background = None;
        rail.border = Border::default();
        rail.scroller.background = Background::Color(if shown {
            t.field_border
        } else {
            Color::TRANSPARENT
        });
        rail.scroller.border = rounded(Color::TRANSPARENT, 0.0, 4.0);
    }
    style
}

pub fn bar(theme: &Theme) -> progress_bar::Style {
    let t = tone(theme);
    progress_bar::Style {
        background: Background::Color(t.glass_strong),
        bar: accent(&t, 0.0, 1.0),
        border: rounded(Color::TRANSPARENT, 0.0, 3.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_has_no_shadow_only_on_the_cpu_renderer() {
        flat_menu(true);
        assert_eq!(menu(&Theme::Dark).shadow, Shadow::default());
        flat_menu(false);
        assert!(menu(&Theme::Dark).shadow.color.a > 0.0);
    }
}
