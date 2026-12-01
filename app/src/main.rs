use std::path::PathBuf;

use cicerone_app::guide::Source;

fn main() {
    let source = match rune::tooling::extra_args().first() {
        Some(path) => Source::Path(PathBuf::from(path)),
        None => Source::Newest,
    };
    cicerone_app::app(source).run();
}
