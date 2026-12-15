//! "Groove": a deep violet night theme and a lilac day theme with translucent
//! glass panels and a violet-to-pink accent. The mode follows the system.

use iced::gradient::Linear;
use iced::overlay::menu;
use iced::theme::{Mode, Palette, palette};
use iced::widget::{
    button, checkbox, container, pick_list, progress_bar, scrollable, text, text_editor, text_input,
};
use iced::{Background, Border, Color, Gradient, Radians, Shadow, Theme, Vector};

const NIGHT: Palette = Palette {
    background: Color::from_rgb8(0x0D, 0x0A, 0x1F),
    text: Color::from_rgb8(0xEC, 0xE8, 0xFA),
    primary: Color::from_rgb8(0x8B, 0x5C, 0xF6),
    success: Color::from_rgb8(0x34, 0xD3, 0x99),
    warning: Color::from_rgb8(0xFB, 0xBF, 0x24),
    danger: Color::from_rgb8(0xFB, 0x71, 0x85),
};

const DAY: Palette = Palette {
    background: Color::from_rgb8(0xF4, 0xF0, 0xFD),
    text: Color::from_rgb8(0x1F, 0x1A, 0x33),
    primary: Color::from_rgb8(0x7C, 0x3A, 0xED),
    success: Color::from_rgb8(0x05, 0x96, 0x69),
    warning: Color::from_rgb8(0xD9, 0x77, 0x06),
    danger: Color::from_rgb8(0xE1, 0x1D, 0x48),
};

pub const RADIUS: f32 = 12.0;
pub const CARD_RADIUS: f32 = 18.0;

pub fn groove(mode: Mode) -> Theme {
    match mode {
        Mode::Light => Theme::custom("Groove Day", DAY),
        Mode::Dark | Mode::None => Theme::custom("Groove Night", NIGHT),
    }
}

/// The colors the widgets share, worked out from the theme's palette.
struct Tone {
    dark: bool,
    text: Color,
    muted: Color,
    accent: Color,
    accent2: Color,
    success: Color,
    danger: Color,
    /// Panels and idle buttons.
    glass: Color,
    glass_strong: Color,
    border: Color,
    field: Color,
    field_border: Color,
    menu: Color,
}

fn white(alpha: f32) -> Color {
    Color::from_rgba(1.0, 1.0, 1.0, alpha)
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
    let tint = |alpha| Color {
        a: alpha,
        ..p.primary
    };
    if dark {
        Tone {
            dark,
            text: p.text,
            muted: mix(p.text, p.background, 0.45),
            accent: p.primary,
            accent2: Color::from_rgb8(0xEC, 0x48, 0x99),
            success: p.success,
            danger: p.danger,
            glass: white(0.06),
            glass_strong: white(0.12),
            border: white(0.11),
            field: white(0.07),
            field_border: white(0.15),
            menu: Color::from_rgb8(0x1B, 0x14, 0x36),
        }
    } else {
        Tone {
            dark,
            text: p.text,
            muted: mix(p.text, p.background, 0.4),
            accent: p.primary,
            accent2: Color::from_rgb8(0xDB, 0x27, 0x77),
            success: p.success,
            danger: p.danger,
            glass: white(0.62),
            glass_strong: white(0.92),
            border: tint(0.16),
            field: white(0.85),
            field_border: tint(0.26),
            menu: Color::WHITE,
        }
    }
}

fn gradient(angle: f32, stops: &[(f32, Color)]) -> Background {
    let linear = stops
        .iter()
        .fold(Linear::new(Radians(angle)), |linear, &(at, color)| {
            linear.add_stop(at, color)
        });
    Background::Gradient(Gradient::Linear(linear))
}

/// Violet to pink; `lift` brightens it, `fade` makes it see-through.
fn accent(t: &Tone, lift: f32, fade: f32) -> Background {
    let shade = |color: Color| {
        let lifted = if lift >= 0.0 {
            mix(color, Color::WHITE, lift)
        } else {
            mix(color, Color::BLACK, -lift)
        };
        lifted.scale_alpha(fade)
    };
    gradient(
        std::f32::consts::FRAC_PI_2,
        &[(0.0, shade(t.accent)), (1.0, shade(t.accent2))],
    )
}

fn rounded(color: Color, width: f32, radius: f32) -> Border {
    Border {
        color,
        width,
        radius: radius.into(),
    }
}

fn glow(color: Color, strength: f32) -> Shadow {
    Shadow {
        color: color.scale_alpha(strength),
        offset: Vector::new(0.0, 4.0),
        blur_radius: 16.0,
    }
}

// Containers

/// The window background: a slow diagonal wash of violet.
pub fn backdrop(theme: &Theme) -> container::Style {
    let t = tone(theme);
    let stops = if t.dark {
        [
            (0.0, Color::from_rgb8(0x24, 0x14, 0x52)),
            (0.5, Color::from_rgb8(0x0D, 0x0A, 0x1F)),
            (1.0, Color::from_rgb8(0x2A, 0x0D, 0x3A)),
        ]
    } else {
        [
            (0.0, Color::from_rgb8(0xE9, 0xE0, 0xFF)),
            (0.5, Color::from_rgb8(0xF7, 0xF3, 0xFF)),
            (1.0, Color::from_rgb8(0xFF, 0xE4, 0xF1)),
        ]
    };
    container::Style {
        background: Some(gradient(2.4, &stops)),
        text_color: Some(t.text),
        ..container::Style::default()
    }
}

/// A frosted panel.
pub fn card(theme: &Theme) -> container::Style {
    let t = tone(theme);
    container::Style {
        background: Some(Background::Color(t.glass)),
        border: rounded(t.border, 1.0, CARD_RADIUS),
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(if t.dark { 0.35 } else { 0.08 }),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 30.0,
        },
        ..container::Style::default()
    }
}

/// The groove the segmented control slides in.
pub fn track(theme: &Theme) -> container::Style {
    let t = tone(theme);
    container::Style {
        background: Some(Background::Color(t.field)),
        border: rounded(t.field_border, 1.0, RADIUS + 4.0),
        ..container::Style::default()
    }
}

/// A quiet panel inside a card.
pub fn inset(theme: &Theme) -> container::Style {
    let t = tone(theme);
    container::Style {
        background: Some(Background::Color(t.glass)),
        border: rounded(t.border, 1.0, 14.0),
        ..container::Style::default()
    }
}

/// The app mark next to the title.
pub fn badge(theme: &Theme) -> container::Style {
    let t = tone(theme);
    container::Style {
        background: Some(accent(&t, 0.0, 1.0)),
        border: rounded(Color::TRANSPARENT, 0.0, 12.0),
        text_color: Some(Color::WHITE),
        shadow: glow(t.accent, 0.5),
        ..container::Style::default()
    }
}

/// Stands in for a missing cover.
pub fn placeholder(theme: &Theme) -> container::Style {
    let t = tone(theme);
    container::Style {
        background: Some(Background::Color(t.glass_strong)),
        border: rounded(t.border, 1.0, 10.0),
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

pub fn highlight(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(mix(tone(theme).accent, tone(theme).accent2, 0.35)),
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
    let (lift, fade, strength) = match status {
        button::Status::Active => (0.0, 1.0, 0.35),
        button::Status::Hovered => (0.14, 1.0, 0.55),
        button::Status::Pressed => (-0.14, 1.0, 0.2),
        button::Status::Disabled => (0.0, 0.35, 0.0),
    };
    button::Style {
        background: Some(accent(&t, lift, fade)),
        text_color: Color::WHITE.scale_alpha(fade.max(0.6)),
        shadow: glow(t.accent, strength),
        ..button_base(RADIUS)
    }
}

pub fn glass(theme: &Theme, status: button::Status) -> button::Style {
    let t = tone(theme);
    let (fill, line) = match status {
        button::Status::Active => (t.glass, t.border),
        button::Status::Hovered => (t.glass_strong, t.field_border),
        button::Status::Pressed => (t.field, t.field_border),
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
        ..button_base(8.0)
    }
}

/// A row of the track list.
pub fn row_item(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let t = tone(theme);
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (fill, line) = match (selected, hovered) {
            (true, _) => (t.glass_strong, t.accent.scale_alpha(0.7)),
            (false, true) => (t.glass, t.border),
            (false, false) => (Color::TRANSPARENT, Color::TRANSPARENT),
        };
        button::Style {
            background: Some(Background::Color(fill)),
            text_color: t.text,
            border: rounded(line, 1.0, RADIUS),
            ..button_base(RADIUS)
        }
    }
}

/// One choice of the segmented control; the active one is the thumb.
pub fn segment(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let t = tone(theme);
        if active {
            return button::Style {
                background: Some(accent(&t, 0.0, 1.0)),
                shadow: glow(t.accent, 0.45),
                ..button_base(RADIUS)
            };
        }
        let fill = match status {
            button::Status::Hovered | button::Status::Pressed => t.glass_strong,
            _ => Color::TRANSPARENT,
        };
        button::Style {
            background: Some(Background::Color(fill)),
            text_color: t.muted,
            ..button_base(RADIUS)
        }
    }
}

// Inputs

pub fn input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let t = tone(theme);
    let (fill, line, width) = match status {
        text_input::Status::Active => (t.field, t.field_border, 1.0),
        text_input::Status::Hovered => (t.field, mix(t.field_border, t.accent, 0.5), 1.0),
        text_input::Status::Focused { .. } => (t.glass_strong, t.accent, 1.5),
        text_input::Status::Disabled => (t.glass, t.border, 1.0),
    };
    let disabled = status == text_input::Status::Disabled;
    text_input::Style {
        background: Background::Color(fill),
        border: rounded(line, width, RADIUS),
        icon: t.muted,
        placeholder: t.muted.scale_alpha(0.8),
        value: if disabled { t.muted } else { t.text },
        selection: t.accent.scale_alpha(0.4),
    }
}

pub fn editor(theme: &Theme, status: text_editor::Status) -> text_editor::Style {
    let t = tone(theme);
    let (fill, line, width) = match status {
        text_editor::Status::Active => (t.field, t.field_border, 1.0),
        text_editor::Status::Hovered => (t.field, mix(t.field_border, t.accent, 0.5), 1.0),
        text_editor::Status::Focused { .. } => (t.glass_strong, t.accent, 1.5),
        text_editor::Status::Disabled => (t.glass, t.border, 1.0),
    };
    text_editor::Style {
        background: Background::Color(fill),
        border: rounded(line, width, RADIUS),
        placeholder: t.muted.scale_alpha(0.8),
        value: if status == text_editor::Status::Disabled {
            t.muted
        } else {
            t.text
        },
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

pub fn menu(theme: &Theme) -> menu::Style {
    let t = tone(theme);
    menu::Style {
        background: Background::Color(t.menu),
        border: rounded(t.field_border, 1.0, RADIUS),
        text_color: t.text,
        selected_text_color: Color::WHITE,
        selected_background: accent(&t, 0.0, 1.0),
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.4),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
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
            1.5,
            6.0,
        ),
        text_color: Some(t.text.scale_alpha(fade)),
    }
}

pub fn scroll(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let t = tone(theme);
    let mut style = scrollable::default(theme, status);
    for rail in [&mut style.vertical_rail, &mut style.horizontal_rail] {
        rail.background = None;
        rail.border = Border::default();
        rail.scroller.background = Background::Color(t.field_border);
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
