use rune::{El, row, text};
use rune_kit::Kit;

use crate::state::State;

pub struct TabItem {
    pub key: String,
    pub label: &'static str,
    pub count: usize,
    pub selected: bool,
}

pub fn tabs(
    items: Vec<TabItem>,
    k: &Kit,
    on_pick: impl Fn(&mut State, usize) + Clone + 'static,
) -> El {
    let tabs = items.into_iter().enumerate().map(|(i, item)| {
        let pick = on_pick.clone();
        let tab = row()
            .key(item.key)
            .h(32.0)
            .px(14.0)
            .gap(6.0)
            .center_y()
            .fill(if item.selected {
                k.c.surface_base
            } else {
                k.c.layer_02
            })
            .border_sides(
                [0.0, 0.0, 0.0, if i == 0 { 0.0 } else { 1.0 }],
                k.c.border_strong,
            )
            .child(
                text(item.label)
                    .font(k.ty.text_small)
                    .color(if item.selected {
                        k.c.text_strong
                    } else {
                        k.c.text_weak
                    })
                    .single_line(),
            )
            .child(
                text(item.count.to_string())
                    .key("count")
                    .font(k.ty.text_small)
                    .color(k.c.text_muted)
                    .single_line(),
            )
            .role("tab")
            .label(format!("{}, {}", item.label, item.count))
            .on_press(move |s: &mut State| pick(s, i));
        k.interactive(tab)
    });
    row()
        .role("tablist")
        .border(1.0, k.c.border_strong)
        .radius(8.0)
        .clip_rounded(8.0)
        .children(tabs)
}
