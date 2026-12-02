use rune::{Chrome, El, Tx, col, row};
use rune_kit::Kit;

use super::link;
use crate::state::State;

const LEAD: f32 = 10.0;
const LINK: f32 = 54.0;
const TRAIL: f32 = 14.0;
const LIGHTS_BOTTOM: f32 = 21.0;
const PAD_Y: f32 = 12.0;
const LINE: f32 = 18.0;

// Never narrower than the default lights, so full screen (inset 0) doesn't shift the title.
fn slot_width(inset: f32) -> f32 {
    inset.max(Chrome::DEFAULT.titlebar_inset()).max(LEAD + LINK) + TRAIL
}

pub fn back_link(k: &Kit) -> El {
    link("← All PRs", k, |s: &mut State, tx: &mut Tx| s.go_home(tx))
        .key("all-prs")
        .label("All PRs")
        .font(k.ty.text_xsmall)
}

pub fn title_bar(key: &str, inset: f32, back: Option<El>, content: El, k: &Kit) -> El {
    let slot = col()
        .key("back-slot")
        .w(slot_width(inset))
        .min_h(LIGHTS_BOTTOM + 6.0 - PAD_Y + LINE)
        .self_stretch()
        .items_start()
        .pl(LEAD)
        .children(back);
    // With no lights drawn (full screen, or none on this platform) the link needn't clear them.
    let slot = if inset > 0.0 {
        slot.justify_end()
    } else {
        slot.justify_center()
    };
    row()
        .key(key)
        .w_full()
        .pr(20.0)
        .py(PAD_Y)
        .center_y()
        .fill(k.c.layer_01)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .window_drag()
        .child(slot)
        .child(content.grow(1.0).min_w(0.0))
}
