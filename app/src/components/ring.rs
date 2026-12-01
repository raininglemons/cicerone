use rune::{Color, El, Tx, el, icon};
use rune_kit::Kit;

use crate::guide::SectionRef;
use crate::state::State;

/// A section's tick: `progress` is (fragments read, fragments), mixed when partly read.
pub fn ring(section: SectionRef, progress: (usize, usize), k: &Kit) -> El {
    let (read, all) = progress;
    let done = all > 0 && read == all;
    let (border, fill) = match (done, read > 0) {
        (true, _) => (k.c.border_active, k.c.border_active),
        (false, true) => (k.c.border_active, Color::TRANSPARENT),
        (false, false) => (k.c.text_faint.alpha(0.6), Color::TRANSPARENT),
    };
    let mark = icon(k.glyph.check, 10.0)
        .color(k.c.bg_base)
        .opacity(if done { 1.0 } else { 0.0 })
        .a11y_hidden();
    let ring = el()
        .size(18.0, 18.0)
        .center()
        .radius(9.0)
        .border(1.5, border)
        .fill(fill)
        .child(mark)
        .role("checkbox")
        .label("Section read")
        // Pointer only: in the sidebar's focus group the arrows step through the rows.
        .focusable(false)
        .on_press_tx(move |s: &mut State, tx: &mut Tx| {
            s.review_mut().set_section_read(section, !done, tx)
        });
    let ring = if read > 0 && !done {
        ring.checked_mixed()
    } else {
        ring.checked(done)
    };
    k.interactive(ring)
}
