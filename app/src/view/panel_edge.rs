use rune::{Cursor, Drag, El, Orientation, Phase, Tx, el};
use rune_kit::Kit;

use crate::state::State;

pub const PANEL_W: f32 = 420.0;
const MIN_W: f32 = 320.0;
const READER_MIN_W: f32 = 480.0;
const HIT_W: f32 = 6.0;
const LINE_W: f32 = 2.0;

/// The thread panel's width beside the reader in a window `window_w` wide: as dragged (else
/// 420), at least 320, and never leaving the reader under 480.
pub fn panel_width(dragged: Option<f32>, window_w: f32) -> f32 {
    let max = (window_w - READER_MIN_W).max(MIN_W);
    dragged.unwrap_or(PANEL_W).clamp(MIN_W, max)
}

pub fn panel_edge(w: f32, window_w: f32, k: &Kit) -> El {
    let line = el()
        .pin(Some((HIT_W - LINE_W) / 2.0), Some(0.0), None, Some(0.0))
        .w(LINE_W)
        .fill(k.c.border_active)
        .group_opacity(0.0, 1.0);
    el().key("panel-edge")
        .pin(None, Some(0.0), Some(w - HIT_W / 2.0), Some(0.0))
        .w(HIT_W)
        .role("separator")
        .orientation(Orientation::Vertical)
        .label("Resize thread panel")
        .cursor(Cursor::ResizeEw)
        .hover_group_pointer()
        .on_drag(
            move |s: &mut State, d: &mut Drag, tx: &mut Tx| match d.phase {
                Phase::Down => d.data = w,
                Phase::Move => {
                    s.panel_w = Some(panel_width(Some(d.data - d.dx), window_w));
                    tx.instant();
                }
                Phase::Up if d.cancelled() => s.panel_w = Some(d.data),
                Phase::Up => {}
            },
        )
        .on_double_press(|s: &mut State| s.panel_w = None)
        .child(line)
}
