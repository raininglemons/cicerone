use rune::{El, el, row, text};
use rune_kit::{Kit, StateColors};

pub fn banner(message: impl Into<String>, tone: StateColors, action: Option<El>, k: &Kit) -> El {
    let message = text(message.into()).font(k.ty.body).color(tone.fg).wrap();
    banner_with(message, tone, action.into_iter().collect())
}

/// A banner whose message is any element, such as a sentence holding links, with several actions.
pub fn banner_with(message: El, tone: StateColors, actions: Vec<El>) -> El {
    row()
        .w_full()
        .gap(12.0)
        .px(14.0)
        .py(10.0)
        .center_y()
        .radius(10.0)
        .fill(tone.bg.alpha(0.55))
        .border(1.0, tone.icon.alpha(0.3))
        .role("status")
        .child(
            el().size(8.0, 8.0)
                .radius(4.0)
                .fill(tone.icon)
                .a11y_hidden(),
        )
        .child(message.grow(1.0).shrink().min_w(0.0))
        .children(actions)
}
