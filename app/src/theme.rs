use rune::Color;
use rune::color::hex;
use rune_kit::syntax::{Syntax, SyntaxTheme};
use rune_kit::{Kit, MarkdownStyle, PaletteSeed, StateColors};

use crate::schema::TicketCheckVerdict;

struct Palette {
    seed: [&'static str; 3],
    layers: [&'static str; 3],
    border: &'static str,
    border_strong: &'static str,
    muted: &'static str,
    faint: &'static str,
    weak: &'static str,
    link: &'static str,
    tones: [[&'static str; 3]; 4],
    extra: Extra,
}

/// Colours the kit has no token for.
#[derive(Clone, Copy)]
pub struct Extra {
    pub control: &'static str,
    pub primary_hover: &'static str,
    pub on_primary: &'static str,
    pub done: &'static str,
    pub idle: &'static str,
    pub attention: &'static str,
    pub failed: &'static str,
    pub failed_text: &'static str,
    pub unreached: &'static str,
    pub now: &'static str,
    pub alert: &'static str,
    pub alert_border: &'static str,
    pub shadow: f32,
}

const DARK: Palette = Palette {
    seed: ["#141517", "#e6e7e9", "#4c8dff"],
    layers: ["#17181b", "#1b1c1f", "#23262b"],
    border: "#2a2c30",
    border_strong: "#34373c",
    muted: "#9a9da3",
    faint: "#7d8087",
    weak: "#cfd1d4",
    link: "#8ab4ff",
    tones: [
        ["#2b3a55", "#b3ceff", "#4c8dff"],
        ["#1f3a2a", "#8fe0a8", "#6fd08c"],
        ["#45331a", "#ffc979", "#ffc979"],
        ["#45201e", "#ffb4ab", "#ff8a80"],
    ],
    extra: Extra {
        control: "#1f2124",
        primary_hover: "#6a9fff",
        on_primary: "#0b1220",
        done: "#3fb96a",
        idle: "#4a4d53",
        attention: "#e3a33b",
        failed: "#ff7a7a",
        failed_text: "#ffb3b3",
        unreached: "#6d7076",
        now: "#ffffff",
        alert: "#221819",
        alert_border: "#5a2a2a",
        shadow: 0.35,
    },
};

const LIGHT: Palette = Palette {
    seed: ["#f9fafb", "#1e2025", "#2668dc"],
    layers: ["#f3f4f6", "#eff1f3", "#e3e6ea"],
    border: "#dcdfe3",
    border_strong: "#c8ccd2",
    muted: "#53575f",
    faint: "#6b6f77",
    weak: "#3a3d44",
    link: "#1a5ad0",
    tones: [
        ["#e1ebfd", "#2a52a3", "#2668dc"],
        ["#def4e3", "#17663a", "#1b7a40"],
        ["#fdebd0", "#7a4d00", "#b87400"],
        ["#fde5e2", "#9a2f2a", "#c03a33"],
    ],
    extra: Extra {
        control: "#ffffff",
        primary_hover: "#1a5ad0",
        on_primary: "#f9fafb",
        done: "#1b7a40",
        idle: "#a0a3a9",
        attention: "#b87400",
        failed: "#c03a33",
        failed_text: "#9a2f2a",
        unreached: "#7f838a",
        now: "#1e2025",
        alert: "#fde5e2",
        alert_border: "#f0c8c3",
        shadow: 0.12,
    },
};

/// The mockups' dark palette, or the light one the owner approved (2026-12-02). Chrome (header,
/// sidebar) is `layer_01`, cards `layer_02`, the selected row `layer_03`, body prose `text_weak`,
/// links `text_accent`, role pills `info`.
pub fn kit(dark: bool) -> Kit {
    let p = if dark { &DARK } else { &LIGHT };
    let [bg, fg, accent] = p.seed.map(c);
    let mut k = Kit::from_palette(PaletteSeed { bg, fg, accent });
    [k.c.layer_01, k.c.layer_02, k.c.layer_03] = p.layers.map(c);
    k.c.border_muted = c(p.border);
    k.c.border_base = c(p.border);
    k.c.border_strong = c(p.border_strong);
    k.c.text_muted = c(p.muted);
    k.c.text_faint = c(p.faint);
    k.c.text_weak = c(p.weak);
    k.c.text_accent = c(p.link);
    k.c.surface_base = c(p.border);
    k.c.border_active = accent;
    [k.c.info, k.c.success, k.c.warning, k.c.danger] = p.tones.map(tone);
    if !dark {
        k.c.bg_button_neutral = c(p.extra.control);
        // The approved light mockups draw submit buttons in the accent, not near-black.
        k.c.bg_icon_button_contrast = accent;
    }
    k
}

pub fn extra(k: &Kit) -> Extra {
    if k.dark { DARK.extra } else { LIGHT.extra }
}

pub fn control(k: &Kit) -> Color {
    c(extra(k).control)
}

/// A secondary control is white in light; in dark it keeps `dark`, the fill it always had.
pub fn secondary(k: &Kit, dark: Color) -> Color {
    if k.dark { dark } else { control(k) }
}

/// The kit for rune-kit's fields and segmented controls, which fill with `bg_base`: in light,
/// white with a `border_strong` outline.
pub fn controls(k: &Kit) -> Kit {
    let mut controls = k.clone();
    if !k.dark {
        controls.c.bg_base = control(k);
        controls.c.border_base = k.c.border_strong;
    }
    controls
}

/// `from_kit` at light's lightness leaves strings and types under 4.5:1 on added and deleted
/// rows, so light takes the same hues at OKLCH L 0.47, C 0.12.
pub fn syntax(k: &Kit) -> SyntaxTheme {
    let theme = SyntaxTheme::from_kit(k);
    if k.dark {
        return theme;
    }
    [
        (Syntax::Keyword, "#6b4690"),
        (Syntax::String, "#256c2c"),
        (Syntax::Number, "#8a4700"),
        (Syntax::Type, "#006e70"),
        (Syntax::Function, "#255b9c"),
        (Syntax::Property, "#923945"),
        (Syntax::Variable, "#33363c"),
    ]
    .into_iter()
    .fold(theme, |theme, (kind, colour)| theme.with(kind, c(colour)))
}

pub fn markdown(k: &Kit) -> MarkdownStyle {
    MarkdownStyle::from_kit(k).syntax_theme(syntax(k))
}

pub fn verdict(k: &Kit, verdict: TicketCheckVerdict) -> StateColors {
    match verdict {
        TicketCheckVerdict::Met => k.c.success,
        TicketCheckVerdict::NotMet => k.c.danger,
        TicketCheckVerdict::Unclear => k.c.warning,
    }
}

fn tone([bg, fg, icon]: [&str; 3]) -> StateColors {
    StateColors {
        bg: c(bg),
        fg: c(fg),
        border: c(bg),
        icon: c(icon),
    }
}

pub fn c(s: &str) -> Color {
    hex(s).expect("a #rrggbb colour")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (a.luminance(), b.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn light_text_meets_its_contrast_targets() {
        let k = kit(false);
        let bg = k.c.bg_base;
        for (name, colour, on, target) in [
            ("text_base", k.c.text_base, bg, 4.5),
            ("text_weak", k.c.text_weak, bg, 4.5),
            ("text_muted", k.c.text_muted, bg, 4.5),
            ("text_accent", k.c.text_accent, bg, 4.5),
            ("text_faint", k.c.text_faint, bg, 3.0),
            ("ink on a primary button", bg, k.c.bg_accent, 4.5),
        ] {
            let ratio = contrast(colour, on);
            assert!(ratio >= target, "{name} is {ratio:.2}:1, under {target}:1");
        }
    }
}
