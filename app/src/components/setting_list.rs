use rune::{Cursor, El, Tx, col, row, text};
use rune_kit::Kit;

use crate::state::State;
use crate::theme::{self, c};

pub type Press = Box<dyn Fn(&mut State, &mut Tx)>;

#[derive(Clone, Copy)]
pub enum Size {
    Row,
    Card,
    Field,
}

/// A Settings button: outlined grey, or the accent when `primary`; no press disables it.
pub fn setting_button(label: &str, size: Size, primary: bool, k: &Kit, on: Option<Press>) -> El {
    let x = theme::extra(k);
    let (h, px, radius, font) = match size {
        Size::Row => (28.0, 12.0, 7.0, k.ty.text_xsmall),
        Size::Card => (32.0, 14.0, 8.0, k.ty.text_small),
        Size::Field => (34.0, 16.0, 8.0, k.ty.text_small),
    };
    let (fill, hover, ink, font) = if primary {
        let strong = rune::TextStyle {
            weight: 600.0,
            ..font
        };
        (
            k.c.border_active,
            c(x.primary_hover),
            c(x.on_primary),
            strong,
        )
    } else {
        (theme::control(k), k.c.layer_03, k.c.text_base, font)
    };
    let mut b = row()
        .role("button")
        .label(label)
        .h(h)
        .px(px)
        .center()
        .radius(radius)
        .fill(fill)
        .child(
            text(label)
                .font(font)
                .color(ink)
                .single_line()
                .a11y_hidden(),
        );
    if !primary {
        b = b.border(1.0, k.c.border_strong);
    }
    match on {
        Some(on) => b
            .hover_fill(hover)
            .focusable(true)
            .focus_ring(2.0, 2.0, k.c.border_active)
            .cursor(Cursor::Pointer)
            .on_press_tx(move |s: &mut State, tx: &mut Tx| on(s, tx)),
        None => b.disabled(true).opacity(0.45),
    }
}

/// One entry of a list: a 40 pt row on the page colour holding its content, then its buttons.
pub fn entry(key: impl Into<String>, content: El, actions: Vec<El>, k: &Kit) -> El {
    row()
        .key(key.into())
        .w_full()
        .min_h(40.0)
        .gap(12.0)
        .pl(12.0)
        .pr(8.0)
        .py(6.0)
        .center_y()
        .radius(8.0)
        .fill(k.c.bg_base)
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(10.0)
                .center_y()
                .child(content),
        )
        .child(row().gap(6.0).center_y().children(actions))
}

pub fn entry_text(words: impl Into<String>, k: &Kit) -> El {
    text(words.into())
        .font(k.ty.body)
        .color(k.c.text_base)
        .single_line()
        .truncate()
        .shrink()
        .min_w(0.0)
}

pub fn entries(rows: Vec<El>, empty: Option<(&str, &str)>, k: &Kit) -> El {
    match empty {
        Some((key, words)) if rows.is_empty() => text(words)
            .key(key)
            .font(k.ty.text_small.lh(19.5))
            .color(k.c.text_muted)
            .wrap()
            .w_full()
            .px(12.0)
            .py(10.0)
            .radius(8.0)
            .fill(k.c.bg_base),
        _ => col().w_full().gap(6.0).children(rows),
    }
}

pub fn add_row(fields: Vec<El>, add: El, error: Option<El>) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .children(fields)
                .child(add),
        )
        .children(error)
}

pub fn problem(key: impl Into<String>, message: impl Into<String>, k: &Kit) -> El {
    text(message.into())
        .key(key.into())
        .role("alert")
        .font(k.ty.text_xsmall)
        .color(k.c.danger.fg)
        .wrap()
        .w_full()
        .selectable(true)
}
