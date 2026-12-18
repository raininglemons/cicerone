use rune::{Cx, El, col, row};
use rune_kit::Kit;

use super::draft_panel::draft_panel;
use super::feedback_dialog::feedback_dialog;
use super::header::header;
use super::home::home;
use super::new_head::new_head;
use super::overview::overview;
use super::panel_edge::{panel_edge, panel_width};
use super::problem::problem;
use super::progress::progress;
use super::reader::reader;
use super::remove_guide::remove_guide;
use super::settings::settings;
use super::setup::setup;
use super::sidebar::sidebar;
use super::submit_dialog::submit_dialog;
use super::thread_panel::thread_panel;
use super::toast::toasts;
use crate::state::{Panel, Phase, Review, Screen, State};
use crate::theme;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = theme::kit(s.dark(cx.system_dark()));
    let screen = match &s.phase {
        _ if s.settings.open => settings(s, &k, cx),
        Phase::Setup => setup(s, &k, cx),
        Phase::Home => home(s, &k, cx),
        Phase::Progress(id) => progress(s, id, &k, cx),
        Phase::Problem(error) => problem(error, &k),
        Phase::Ready(review) => review_screen(s, review, &k, cx),
    };
    col()
        .w_full()
        .h_full()
        .child(screen)
        .children(toasts(s, &k, cx))
}

/// The thread and draft panels take the sidebar's place, so the diff keeps its width beside them.
fn review_screen(s: &State, review: &Review, k: &Kit, cx: &mut Cx<State>) -> El {
    let main = match review.screen {
        Screen::Overview => overview(s, review, k, cx),
        Screen::Reader => reader(s, k),
    };
    let header = header(s, review, cx.titlebar_inset(), k);
    let mut layer = Vec::new();
    // Keyed, so a banner appearing above it does not mount the reader again at the top.
    let body = row().key("review-body").w_full().grow(1.0).min_h(0.0);
    let body = match (&review.panel, review.screen) {
        (Some(panel), Screen::Reader) => {
            let window_w = cx
                .layout_size("header")
                .map_or(f32::INFINITY, |size| size[0]);
            let w = panel_width(s.panel_w, window_w);
            let panel = match panel {
                Panel::Thread(_) | Panel::New { .. } => thread_panel(s, w, k, cx),
                Panel::Draft(_) | Panel::NewDraft { .. } => draft_panel(s, w, k, cx),
            };
            body.child(main)
                .child(panel)
                .child(panel_edge(w, window_w, k))
        }
        _ => body.child(sidebar(s, review, k, &mut layer)).child(main),
    };
    submit_dialog(s, review, k, &mut layer);
    feedback_dialog(s, review, k, &mut layer);
    remove_guide(s, review, k, &mut layer);
    let screen = col()
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(header)
        .children(new_head(s, review, k))
        .child(body);
    rune_kit::root(screen, layer)
}
