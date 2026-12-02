use rune::{Cx, El, col, row};
use rune_kit::Kit;

use super::header::header;
use super::home::home;
use super::overview::overview;
use super::panel_edge::{panel_edge, panel_width};
use super::problem::problem;
use super::progress::progress;
use super::reader::reader;
use super::setup::setup;
use super::sidebar::sidebar;
use super::thread_panel::thread_panel;
use super::toast::toasts;
use crate::state::{Phase, Review, Screen, State};
use crate::theme;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = theme::kit();
    let screen = match &s.phase {
        Phase::Setup => setup(s, &k, cx),
        Phase::Home => home(s, &k, cx),
        Phase::Progress(id) => progress(s, id, &k, cx),
        Phase::Problem(error) => problem(error, &k),
        Phase::Ready(review) => review_screen(s, review, &k, cx),
    };
    match toasts(s, &k, cx) {
        Some(toasts) => col().w_full().h_full().child(screen).child(toasts),
        None => screen,
    }
}

/// The thread panel takes the sidebar's place, so the diff keeps its width beside it.
fn review_screen(s: &State, review: &Review, k: &Kit, cx: &mut Cx<State>) -> El {
    let main = match review.screen {
        Screen::Overview => overview(review, k, cx),
        Screen::Reader => reader(s, k),
    };
    let header = header(review, cx.titlebar_inset(), k);
    let body = row().w_full().grow(1.0).min_h(0.0);
    let body = if review.screen == Screen::Reader && review.panel.is_some() {
        let window_w = cx
            .layout_size("header")
            .map_or(f32::INFINITY, |size| size[0]);
        let w = panel_width(s.panel_w, window_w);
        body.child(main)
            .child(thread_panel(s, w, k, cx))
            .child(panel_edge(w, window_w, k))
    } else {
        body.child(sidebar(review, k, cx)).child(main)
    };
    col()
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(header)
        .child(body)
}
