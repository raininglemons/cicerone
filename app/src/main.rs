fn main() {
    let dir = rune::tooling::extra_args()
        .first()
        .expect("usage: cicerone-app <guide dir>")
        .into();
    cicerone_app::app(dir).run();
}
