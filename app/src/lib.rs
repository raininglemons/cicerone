pub mod components;
pub mod guide;
pub mod keys;
pub mod read;
pub mod schema;
pub mod state;
pub mod theme;
pub mod view;

use std::env;
use std::path::PathBuf;
use std::time::Duration;

use rune::{App, AppSpec, Tx, Waker};

use crate::guide::{Source, load, locate};
use crate::read::{Writer, read_marks};
use crate::state::{Phase, Review, State};

pub fn app(source: Source) -> App<State> {
    let spec = AppSpec {
        min_size: Some((960.0, 600.0)),
        families: ("Inter", "ui-monospace, Inter"),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(keys::on_key),
        ..AppSpec::new(
            "Cicerone",
            (1440.0, 900.0),
            || unreachable!("App::init builds the state"),
            view::shell::view,
        )
    };
    App::new(spec)
        .init(move || launch(&source))
        .on_close(flush)
        .on_quit(flush)
}

fn launch(source: &Source) -> State {
    let opened = locate(source, &home()).and_then(|paths| {
        let readstate = paths.change_dir.join("readstate.json");
        let guide = load(paths)?;
        let (marks, notice) = read_marks(&readstate);
        Ok(Review::new(guide, marks, Writer::new(readstate), notice))
    });
    let phase = match opened {
        Ok(review) => Phase::Ready(Box::new(review)),
        Err(error) => Phase::Problem(error),
    };
    State { phase }
}

/// `$CICERONE_HOME`, else `~/.cicerone`, as the core resolves it.
fn home() -> PathBuf {
    match env::var_os("CICERONE_HOME").filter(|home| !home.is_empty()) {
        Some(home) => PathBuf::from(home),
        None => rune::dirs::home().unwrap_or_default().join(".cicerone"),
    }
}

fn setup(s: &mut State, waker: Waker) {
    if let Phase::Ready(review) = &mut s.phase {
        review.writer.set_waker(waker);
    }
}

fn poll(s: &mut State, _now: f64, _tx: &mut Tx) -> bool {
    match &mut s.phase {
        Phase::Ready(review) => review.drain_writer(),
        Phase::Problem(_) => false,
    }
}

fn flush(s: &mut State, _tx: &mut Tx) {
    if let Phase::Ready(review) = &mut s.phase
        && let Err(why) = review.writer.flush(Duration::from_secs(2))
    {
        eprintln!("cicerone-app: read state not saved before closing: {why}");
    }
}
