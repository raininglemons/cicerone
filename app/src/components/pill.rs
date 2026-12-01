use rune::{El, row, text};
use rune_kit::{Kit, StateColors};

pub fn pill(label: impl Into<String>, tone: StateColors, k: &Kit) -> El {
    row().px(9.0).py(3.0).radius(10.0).fill(tone.bg).child(
        text(label.into())
            .font(k.ty.text_xsmall_medium)
            .color(tone.fg),
    )
}
