pub mod asks;
pub mod components;
pub mod drafts;
pub mod feedback;
pub mod guide;
pub mod home;
pub mod host;
pub mod keys;
pub mod merge;
pub mod orders;
pub mod plans;
pub mod process;
pub mod read;
pub mod runs;
pub mod schema;
pub mod settings;
pub mod setup;
pub mod state;
pub mod submit;
pub mod theme;
pub mod tidy;
pub mod toasts;
pub mod view;

use std::env;
use std::path::PathBuf;

use rune::{App, AppSpec, Tx, Waker};

use crate::guide::Source;
use crate::process::{Cicerone, login_path};
use crate::state::State;

pub struct Launch {
    pub source: Source,
    pub home: PathBuf,
    pub cicerone: Cicerone,
}

/// `$CICERONE_HOME` else `~/.cicerone`, as the core resolves it; `$CICERONE_BIN`, else the core in the
/// app bundle, else `cicerone` on `PATH`.
pub fn app(source: Source) -> App<State> {
    let cicerone = match (non_empty_var("CICERONE_BIN"), bundled_core()) {
        (Some(bin), _) => Cicerone {
            bin,
            env: Vec::new(),
        },
        // Opened from Finder, the app has launchd's PATH, without node or the CLIs the core starts.
        (None, Some(bin)) => Cicerone {
            bin,
            env: login_path()
                .map(|path| vec![("PATH".into(), path)])
                .unwrap_or_default(),
        },
        (None, None) => Cicerone {
            bin: PathBuf::from("cicerone"),
            env: Vec::new(),
        },
    };
    let home = non_empty_var("CICERONE_HOME")
        .unwrap_or_else(|| rune::dirs::home().unwrap_or_default().join(".cicerone"));
    app_with(Launch {
        source,
        home,
        cicerone,
    })
}

pub fn app_with(launch: Launch) -> App<State> {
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
        .init(move || State::launch(launch))
        .on_close(close)
        .on_quit(quit)
}

fn bundled_core() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let core = exe
        .parent()?
        .parent()?
        .join("Resources")
        .join("cicerone.mjs");
    core.is_file().then_some(core)
}

fn non_empty_var(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn setup(s: &mut State, waker: Waker) {
    s.start(waker);
}

fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    s.poll(now, tx)
}

fn close(s: &mut State, _tx: &mut Tx) {
    s.flush_review();
}

fn quit(s: &mut State, _tx: &mut Tx) {
    s.quit();
}
