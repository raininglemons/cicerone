use rune::Color;
use rune::color::hex;
use rune_kit::{Kit, PaletteSeed, StateColors};

use crate::schema::TicketCheckVerdict;

/// The mockups' dark palette. Chrome (header, sidebar) is `layer_01`, cards `layer_02`, the
/// selected row `layer_03`, body prose `text_weak`, links `text_accent`, role pills `info`.
pub fn kit() -> Kit {
    let mut k = Kit::from_palette(PaletteSeed {
        bg: c("#141517"),
        fg: c("#e6e7e9"),
        accent: c("#4c8dff"),
    });
    k.c.layer_01 = c("#17181b");
    k.c.layer_02 = c("#1b1c1f");
    k.c.layer_03 = c("#23262b");
    k.c.border_muted = c("#2a2c30");
    k.c.border_base = c("#2a2c30");
    k.c.border_strong = c("#34373c");
    k.c.text_muted = c("#9a9da3");
    k.c.text_faint = c("#7d8087");
    k.c.text_weak = c("#cfd1d4");
    k.c.text_accent = c("#8ab4ff");
    k.c.surface_base = c("#2a2c30");
    k.c.border_active = c("#4c8dff");
    k.c.info = tone("#2b3a55", "#b3ceff", "#4c8dff");
    k.c.success = tone("#1f3a2a", "#8fe0a8", "#6fd08c");
    k.c.warning = tone("#45331a", "#ffc979", "#ffc979");
    k.c.danger = tone("#45201e", "#ffb4ab", "#ff8a80");
    k
}

pub fn verdict(k: &Kit, verdict: TicketCheckVerdict) -> StateColors {
    match verdict {
        TicketCheckVerdict::Met => k.c.success,
        TicketCheckVerdict::NotMet => k.c.danger,
        TicketCheckVerdict::Unclear => k.c.warning,
    }
}

fn tone(bg: &str, fg: &str, icon: &str) -> StateColors {
    StateColors {
        bg: c(bg),
        fg: c(fg),
        border: c(bg),
        icon: c(icon),
    }
}

fn c(s: &str) -> Color {
    hex(s).expect("a #rrggbb colour")
}
