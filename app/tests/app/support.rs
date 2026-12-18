use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use cicerone_app::Launch;
use cicerone_app::guide::Source;
use cicerone_app::home::Fetch;
use cicerone_app::process::Cicerone;
use cicerone_app::schema::{Fragment, FragmentSet, Guide, ReadMark, ReadState};
use cicerone_app::state::{Panel, State};
use rune::{ElementInfo, Env, Key, KeyEvent, Mods, Pick, Runtime};
use rune_kit::diff::{LineRef, Side};
use serde_json::Value;

pub type Rt = Runtime<State>;

pub const SIZE: (f32, f32) = (1440.0, 900.0);

struct Written {
    home: PathBuf,
    guide_dir: PathBuf,
}

static BASE: OnceLock<Written> = OnceLock::new();
static REGROUP: OnceLock<Written> = OnceLock::new();
static HOME: OnceLock<HomeWritten> = OnceLock::new();
static YARN: Mutex<()> = Mutex::new(());
static BUILT: OnceLock<()> = OnceLock::new();

fn run_dir() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("cicerone-app")
        .join(process::id().to_string())
}

fn written(cell: &'static OnceLock<Written>, regroup: bool) -> &'static Written {
    cell.get_or_init(|| {
        let name = if regroup { "regroup" } else { "base" };
        let home = run_dir().join("shared").join(name);
        let guide_dir = generate(&home, regroup);
        Written { home, guide_dir }
    })
}

/// Compiles the core once: a rebuild while another test runs `cicerone` would let it import half-written files.
#[allow(clippy::disallowed_methods)] // the core is compiled before any fixture writes with it
fn built() -> &'static Path {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    BUILT.get_or_init(|| {
        let out = Command::new("yarn")
            .args(["workspace", "cicerone", "build"])
            .current_dir(root)
            .output()
            .unwrap_or_else(|e| panic!("the app suite needs yarn and node on PATH: {e}"));
        assert!(
            out.status.success(),
            "building the core failed:\n{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    });
    root
}

#[allow(clippy::disallowed_methods)] // the suite's only process: the core writes the fixture guide
pub fn generate(home: &Path, regroup: bool) -> PathBuf {
    let _one_at_a_time = YARN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = built();
    let mut command = Command::new("yarn");
    command
        .args([
            "workspace",
            "cicerone",
            "exec",
            "node",
            "e2e/guideFixture.mjs",
        ])
        .arg(home)
        .current_dir(root);
    if regroup {
        command.arg("--regroup");
    }
    let out = command
        .output()
        .unwrap_or_else(|e| panic!("the app suite needs yarn and node on PATH: {e}"));
    assert!(
        out.status.success(),
        "fixture:guide {} failed:\n{}",
        home.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    PathBuf::from(String::from_utf8(out.stdout).unwrap().trim())
}

#[derive(serde::Deserialize)]
struct HomeWritten {
    home: PathBuf,
    cicerone: PathBuf,
    vars: PathBuf,
}

#[allow(clippy::disallowed_methods)] // the core writes the prepared home and its `cicerone` script
fn home_written() -> &'static HomeWritten {
    HOME.get_or_init(|| {
        let _one_at_a_time = YARN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let root = built();
        let out = run_dir().join("shared").join("home-fixture");
        let run = Command::new("yarn")
            .args([
                "workspace",
                "cicerone",
                "exec",
                "node",
                "e2e/homeFixture.mjs",
            ])
            .arg(&out)
            .current_dir(root)
            .output()
            .unwrap_or_else(|e| panic!("the app suite needs yarn and node on PATH: {e}"));
        assert!(
            run.status.success(),
            "fixture:home {} failed:\n{}",
            out.display(),
            String::from_utf8_lossy(&run.stderr)
        );
        let stdout = String::from_utf8(run.stdout).unwrap();
        serde_json::from_str(stdout.trim()).unwrap()
    })
}

/// A test's own copy of the prepared home, run against the fakes of `scenario`.
pub struct HomeFixture {
    pub home: PathBuf,
    pub log: PathBuf,
    pub scenario: String,
    vars: PathBuf,
}

/// `home_fixture`, with the managed clones and the merged and closed PRs' worktrees made the copy's own.
pub fn home_fixture_with_working_copies(name: &str, scenario: &str) -> HomeFixture {
    let fixture = home_fixture(name, scenario);
    let shared = home_written().home.to_str().unwrap().to_owned();
    let own = fixture.home.to_str().unwrap().to_owned();
    let worktrees = ["acme__tools/pr-5", "acme__gone/pr-4"];
    copy_dir(
        &home_written().home.join("repos"),
        &fixture.home.join("repos"),
    );
    for worktree in worktrees {
        let at = Path::new("worktrees/github").join(worktree);
        copy_dir(&home_written().home.join(&at), &fixture.home.join(&at));
    }
    let mut links: Vec<PathBuf> = worktrees
        .iter()
        .map(|w| fixture.home.join("worktrees/github").join(w).join(".git"))
        .collect();
    for repo in ["acme__tools", "acme__gone"] {
        let registered = fixture
            .home
            .join("repos/github")
            .join(repo)
            .join(".git/worktrees");
        for entry in fs::read_dir(registered).unwrap() {
            links.push(entry.unwrap().path().join("gitdir"));
        }
    }
    for id in ["github/acme__tools/pr-5", "github/acme__gone/pr-4"] {
        links.push(fixture.guide(id).guide_dir.join("guide.json"));
    }
    // Git's own links and the guides' `session.worktree` name the shared home; the copy must not touch it.
    for link in links {
        let text = fs::read_to_string(&link).unwrap();
        assert!(
            text.contains(&shared),
            "{} names the shared home",
            link.display()
        );
        fs::write(&link, text.replace(&shared, &own)).unwrap();
    }
    fixture
}

/// A copy of a recorded scenario in the test's directory, edited, for a variant only one test needs.
pub fn derived_scenario(home: &HomeFixture, from: &str, edit: impl FnOnce(&Path)) -> String {
    let recordings = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/e2e/fakes/recordings");
    let dir = home.home.parent().unwrap().join("scenario");
    copy_dir(&recordings.join(from), &dir);
    edit(&dir);
    dir.to_str().unwrap().to_owned()
}

pub fn home_fixture(name: &str, scenario: &str) -> HomeFixture {
    let written = home_written();
    let dir = run_dir().join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    let home = dir.join("home");
    for entry in ["guides", "cache"] {
        copy_dir(&written.home.join(entry), &home.join(entry));
    }
    fs::copy(written.home.join("config.json"), home.join("config.json")).unwrap();
    let mut vars: Value = serde_json::from_slice(&fs::read(&written.vars).unwrap()).unwrap();
    vars["home"] = Value::from(home.to_str().unwrap());
    let vars_path = dir.join("vars.json");
    fs::write(&vars_path, vars.to_string()).unwrap();
    HomeFixture {
        home,
        log: dir.join("calls.jsonl"),
        scenario: scenario.to_owned(),
        vars: vars_path,
    }
}

impl HomeFixture {
    pub fn launch(&self) -> Rt {
        self.launch_with(Source::Home)
    }

    pub fn launch_with(&self, source: Source) -> Rt {
        self.launch_as(source, home_written().cicerone.clone())
    }

    pub fn launch_as(&self, source: Source, bin: PathBuf) -> Rt {
        let env = [
            ("FAKE_LOG", &self.log),
            ("FAKE_VARS", &self.vars),
            ("FAKE_SCENARIO", &PathBuf::from(&self.scenario)),
        ];
        let launch = Launch {
            source,
            home: self.home.clone(),
            cicerone: Cicerone {
                bin,
                env: env
                    .iter()
                    .map(|(k, v)| (k.into(), v.as_os_str().to_owned()))
                    .collect(),
            },
        };
        let mut rt = cicerone_app::app_with(launch).headless_runtime(SIZE, Env::new(true, 1.0));
        rt.frame(0.0);
        settle(&mut rt);
        rt
    }

    /// As `launch_with`, through a `cicerone` that first logs its argv, for `cicerone_calls`.
    pub fn launch_logged(&self, source: Source) -> Rt {
        self.launch_logged_with(source, "")
    }

    /// `launch_logged`, with `shell` run after the log line, before the real `cicerone`, to fake an answer.
    pub fn launch_logged_with(&self, source: Source, shell: &str) -> Rt {
        let dir = self.home.parent().unwrap();
        let script = dir.join("cicerone-logged");
        let log = dir.join("cicerone-calls.tsv");
        let body = format!(
            "#!/bin/sh\nline=''\nfor a in \"$@\"; do line=\"$line$a\t\"; done\nprintf '%s\\n' \"$line\" >> '{}'\n{shell}\nexec '{}' \"$@\"\n",
            log.display(),
            home_written().cicerone.display()
        );
        fs::write(&script, body).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        self.launch_as(source, script)
    }

    /// The argv of every `cicerone` the app started since `launch_logged`.
    pub fn cicerone_calls(&self) -> Vec<Vec<String>> {
        let log = self.home.parent().unwrap().join("cicerone-calls.tsv");
        let text = fs::read_to_string(log).unwrap_or_default();
        let whole = text.lines().filter(|l| !l.is_empty());
        whole
            .map(|l| {
                l.trim_end_matches('\t')
                    .split('\t')
                    .map(str::to_owned)
                    .collect()
            })
            .collect()
    }

    /// The `cicerone <command>` calls, first argument named.
    pub fn cicerone_runs(&self, command: &str) -> Vec<Vec<String>> {
        let calls = self.cicerone_calls().into_iter();
        calls
            .filter(|argv| argv.first().is_some_and(|c| c == command))
            .collect()
    }

    pub fn config(&self) -> Value {
        serde_json::from_slice(&fs::read(self.home.join("config.json")).unwrap()).unwrap()
    }

    /// The change directory of a row id, and the guide in it at the fixture head.
    pub fn guide(&self, id: &str) -> Fixture {
        let change_dir = self.home.join("guides").join(id);
        let latest: Value =
            serde_json::from_slice(&fs::read(change_dir.join("latest.json")).unwrap()).unwrap();
        let guide_dir = change_dir.join(latest["headSha"].as_str().unwrap());
        Fixture {
            change_dir,
            guide_dir,
        }
    }

    /// The same home and call log, run against the fakes of another scenario.
    pub fn with_scenario(&self, scenario: &str) -> HomeFixture {
        HomeFixture {
            home: self.home.clone(),
            log: self.log.clone(),
            scenario: scenario.to_owned(),
            vars: self.vars.clone(),
        }
    }

    /// A value of the fakes' `FAKE_VARS`, such as `reviewHead`.
    pub fn var(&self, name: &str) -> String {
        let vars: Value = serde_json::from_slice(&fs::read(&self.vars).unwrap()).unwrap();
        let value = vars[name].as_str();
        value
            .unwrap_or_else(|| panic!("vars.json has no {name}"))
            .to_owned()
    }

    /// Rewrites `config.json` through its JSON, before a launch reads it.
    pub fn edit_config(&self, edit: impl FnOnce(&mut Value)) {
        let path = self.home.join("config.json");
        let mut config: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        edit(&mut config);
        fs::write(&path, config.to_string()).unwrap();
    }

    /// Every call the fake CLIs logged, as (tool, argv, pid).
    pub fn calls(&self) -> Vec<(String, Vec<String>, u32)> {
        let calls = self.call_log().into_iter();
        calls.map(|c| (c.tool, c.argv, c.pid)).collect()
    }

    pub fn call_log(&self) -> Vec<Call> {
        let Ok(log) = fs::read(&self.log) else {
            return Vec::new();
        };
        // A fake may be appending its line now; only newline-terminated lines are whole.
        let end = log.iter().rposition(|&b| b == b'\n').map_or(0, |at| at + 1);
        std::str::from_utf8(&log[..end])
            .unwrap()
            .lines()
            .map(|line| {
                let call: Value = serde_json::from_str(line).unwrap();
                let argv = call["argv"].as_array().unwrap();
                let argv = argv.iter().map(|a| a.as_str().unwrap().to_owned());
                Call {
                    tool: call["tool"].as_str().unwrap().to_owned(),
                    argv: argv.collect(),
                    stdin: call["stdin"].as_str().unwrap_or_default().to_owned(),
                    pid: call["pid"].as_u64().unwrap() as u32,
                }
            })
            .collect()
    }
}

pub struct Call {
    pub tool: String,
    pub argv: Vec<String>,
    pub stdin: String,
    pub pid: u32,
}

impl Call {
    pub fn arg(&self, flag: &str) -> Option<&str> {
        let at = self.argv.iter().position(|a| a == flag)?;
        self.argv.get(at + 1).map(String::as_str)
    }

    pub fn has(&self, flag: &str) -> bool {
        self.argv.iter().any(|a| a == flag)
    }
}

#[allow(clippy::disallowed_methods)] // `kill -0` asks whether a pid is alive, portably
pub fn alive(pid: u32) -> bool {
    let probe = Command::new("kill").args(["-0", &pid.to_string()]).output();
    probe.is_ok_and(|out| out.status.success())
}

/// The launch fetch has asked GitHub and answered, so no `prs` is left to log calls.
pub fn fetched(home: &HomeFixture, rt: &mut Rt) -> bool {
    let searched = home
        .calls()
        .iter()
        .any(|(tool, argv, _)| tool == "gh" && argv.first().map(String::as_str) == Some("search"));
    searched && with_state(rt, |s| matches!(s.home.fetch, Fetch::Idle))
}

/// Steps frames, with the real clock moving too, until `done`; generations take seconds.
pub fn wait_for(rt: &mut Rt, what: &str, mut done: impl FnMut(&mut Rt) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        rt.frame(1.0 / 30.0);
        if done(rt) {
            return;
        }
        thread::sleep(Duration::from_millis(15));
    }
    panic!("waited 60 s for {what}; showing {:?}", every_text(rt));
}

/// Steps frames for `wall` of real time, for a check that nothing happens meanwhile.
pub fn idle(rt: &mut Rt, wall: Duration) {
    let deadline = Instant::now() + wall;
    while Instant::now() < deadline {
        rt.frame(1.0 / 30.0);
        thread::sleep(Duration::from_millis(15));
    }
}

pub fn wait_shown(rt: &mut Rt, selector: &str) {
    wait_for(rt, selector, |rt| is_shown(rt, selector));
}

/// Waits for the words, not only the element: an element can show before its text does.
pub fn wait_text(rt: &mut Rt, selector: &str, words: &str) {
    let what = format!("{words:?} in {selector}");
    wait_for(rt, &what, |rt| holds(&texts(rt, selector).join(" "), words));
}

/// The row ids laid out on Home, top to bottom.
pub fn row_ids(rt: &Rt) -> Vec<String> {
    let mut rows: Vec<(f32, String)> = rt
        .elements()
        .into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| {
            let id = e.key.as_deref()?.strip_prefix("row-")?;
            assert!(!id.contains('/'), "row-{id}: a key path splits on '/'");
            Some((e.rect[1], id.replace(':', "/")))
        })
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, id)| id).collect()
}

/// Home's key for a row: rune splits key paths on '/', so the id's '/' is written ':'.
pub fn row_key(id: &str) -> String {
    format!("row-{}", id.replace('/', ":"))
}

pub fn row_state(rt: &Rt, id: &str) -> String {
    row_text(rt, id, "state-text").unwrap_or_else(|| panic!("{id} shows no state"))
}

pub fn row_detail(rt: &Rt, id: &str) -> String {
    row_text(rt, id, "state-detail").unwrap_or_else(|| panic!("{id} shows no detail"))
}

pub fn row_action(rt: &Rt, id: &str) -> String {
    row_text(rt, id, "action").unwrap_or_else(|| panic!("{id} shows no action"))
}

pub fn row_state_is(rt: &Rt, id: &str, prefix: &str) -> bool {
    row_text(rt, id, "state-text").is_some_and(|t| t.starts_with(prefix))
}

fn row_text(rt: &Rt, id: &str, key: &str) -> Option<String> {
    let el = element_in(rt, &row_key(id), key)?;
    el.text.or(el.label).map(|t| as_read(&t))
}

pub fn tap_action(rt: &mut Rt, id: &str) {
    tap(rt, &format!("{}/action", row_key(id)));
}

pub fn regrouped_guide_dir() -> &'static Path {
    &written(&REGROUP, true).guide_dir
}

pub struct Fixture {
    pub change_dir: PathBuf,
    pub guide_dir: PathBuf,
}

impl Fixture {
    pub fn new(name: &str) -> Fixture {
        let base = written(&BASE, false);
        let home = run_dir().join(name);
        if home.exists() {
            fs::remove_dir_all(&home).unwrap();
        }
        copy_dir(&base.home.join("guides"), &home.join("guides"));
        let guide_dir = home.join(base.guide_dir.strip_prefix(&base.home).unwrap());
        let change_dir = guide_dir.parent().unwrap().to_owned();
        Fixture {
            change_dir,
            guide_dir,
        }
    }

    pub fn launch(&self) -> Rt {
        launch(&self.change_dir)
    }

    pub fn guide(&self) -> Guide {
        serde_json::from_slice(&fs::read(self.guide_dir.join("guide.json")).unwrap()).unwrap()
    }

    pub fn fragments(&self) -> Vec<Fragment> {
        let bytes = fs::read(self.guide_dir.join("fragments.json")).unwrap();
        serde_json::from_slice::<FragmentSet>(&bytes)
            .unwrap()
            .fragments
    }

    pub fn fragment(&self, section_id: &str, path: &str) -> Fragment {
        self.fragments()
            .into_iter()
            .find(|f| f.section_id.as_str() == section_id && f.path.as_str() == path)
            .unwrap_or_else(|| panic!("fragments.json has no ({section_id}, {path}) fragment"))
    }

    /// The fragment's position in its section, in fragments.json order: its `df<i>` in the reader.
    pub fn fragment_index(&self, section_id: &str, path: &str) -> usize {
        self.fragments()
            .iter()
            .filter(|f| f.section_id.as_str() == section_id)
            .position(|f| f.path.as_str() == path)
            .unwrap_or_else(|| panic!("fragments.json has no ({section_id}, {path}) fragment"))
    }

    pub fn line_keys(&self, section_id: &str, path: &str) -> Vec<String> {
        let fragment = self.fragment(section_id, path);
        fragment
            .line_keys
            .iter()
            .map(|k| k.as_str().to_owned())
            .collect()
    }

    pub fn section_title(&self, section_id: &str) -> String {
        let guide = self.guide();
        let section = guide.sections.iter().find(|s| s.id.as_str() == section_id);
        section
            .unwrap_or_else(|| panic!("guide.json has no section {section_id}"))
            .title
            .as_str()
            .to_owned()
    }

    pub fn readstate_path(&self) -> PathBuf {
        self.change_dir.join("readstate.json")
    }

    pub fn readstate(&self) -> BTreeMap<String, ReadMark> {
        let bytes = fs::read(self.readstate_path()).expect("readstate.json is written");
        serde_json::from_slice::<ReadState>(&bytes).unwrap().0
    }

    pub fn read_keys(&self) -> Vec<String> {
        let marks = self.readstate();
        marks
            .into_iter()
            .filter(|(_, m)| m.read)
            .map(|(k, _)| k)
            .collect()
    }

    /// Rewrites fragments.json through its JSON, for fields the schema types may not have yet.
    pub fn edit_fragments(&self, edit: impl FnOnce(&mut Vec<Value>)) {
        let path = self.guide_dir.join("fragments.json");
        let mut set: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        edit(set["fragments"].as_array_mut().unwrap());
        fs::write(&path, serde_json::to_vec_pretty(&set).unwrap()).unwrap();
    }

    pub fn edit_guide(&self, edit: impl FnOnce(&mut Value)) {
        let path = self.guide_dir.join("guide.json");
        let mut guide: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        edit(&mut guide);
        fs::write(&path, serde_json::to_vec_pretty(&guide).unwrap()).unwrap();
    }

    /// Points the guide at a copy of its worktree's files whose `HEAD` is `change.json`'s `sha`.
    pub fn copy_worktree(&self, sha: &str) -> PathBuf {
        let home = self.guide_dir.ancestors().nth(4).unwrap();
        let copy = home.join(format!("worktree-at-{sha}"));
        let mut guide = self.json("guide.json");
        let worktree = PathBuf::from(guide["session"]["worktree"].as_str().unwrap());
        copy_dir(&worktree, &copy);
        fs::remove_file(copy.join(".git")).unwrap();
        fs::create_dir(copy.join(".git")).unwrap();
        let at = self.json("change.json")[sha].as_str().unwrap().to_owned();
        fs::write(copy.join(".git/HEAD"), format!("{at}\n")).unwrap();
        guide["session"]["worktree"] = Value::from(copy.to_str().unwrap());
        fs::write(self.guide_dir.join("guide.json"), guide.to_string()).unwrap();
        copy
    }

    pub fn json(&self, file: &str) -> Value {
        serde_json::from_slice(&fs::read(self.guide_dir.join(file)).unwrap()).unwrap()
    }

    /// Every line key of the head's `change.json`.
    pub fn change_keys(&self) -> BTreeSet<String> {
        let change = self.json("change.json");
        let files = change["files"].as_array().unwrap().iter();
        let keys = files.flat_map(|f| f["lineKeys"].as_array().unwrap().iter());
        keys.map(|k| k.as_str().unwrap().to_owned()).collect()
    }

    pub fn take_guide_from(&self, guide_dir: &Path) {
        for file in ["guide.json", "fragments.json"] {
            fs::copy(guide_dir.join(file), self.guide_dir.join(file)).unwrap();
        }
    }
}

pub fn sorted(mut list: Vec<String>) -> Vec<String> {
    list.sort();
    list
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// No `cicerone` exists at `bin`, so a reader test starts no process.
pub fn launch(path: &Path) -> Rt {
    let launch = Launch {
        source: Source::Path(path.to_owned()),
        home: run_dir().join("home"),
        cicerone: Cicerone {
            bin: run_dir().join("no-cicerone"),
            env: Vec::new(),
        },
    };
    let mut rt = cicerone_app::app_with(launch).headless_runtime(SIZE, Env::new(true, 1.0));
    rt.frame(0.0);
    settle(&mut rt);
    rt
}

/// A second of animation time, in frames coarse enough to keep the suite quick.
pub fn settle(rt: &mut Rt) {
    for _ in 0..20 {
        rt.frame(1.0 / 20.0);
    }
}

pub fn with_state<T>(rt: &mut Rt, f: impl FnOnce(&mut State) -> T) -> T {
    let mut out = None;
    rt.update_if(|s, _| {
        out = Some(f(s));
        false
    });
    out.expect("update_if runs its closure")
}

pub fn flush(rt: &mut Rt) {
    let flushed = with_state(rt, |s| s.review_mut().writer.flush(Duration::from_secs(2)));
    flushed.expect("the read state is flushed");
}

pub fn wait_until_saved(rt: &mut Rt) {
    for _ in 0..300 {
        rt.frame(1.0 / 60.0);
        if with_state(rt, |s| s.review().writer.is_idle()) {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the writer was still busy after 300 frames");
}

fn keyed_segments(path: &str) -> Vec<&str> {
    let unkeyed =
        |s: &str| s.len() > 1 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_digit());
    path.split('/').filter(|s| !unkeyed(s)).collect()
}

/// Whether `e` is the element a key path names: its own key last, its keyed ancestors before it.
fn is_at(e: &ElementInfo, selector: &str) -> bool {
    let want: Vec<&str> = selector.split('/').collect();
    e.key.as_deref() == want.last().copied() && keyed_segments(&e.path).ends_with(&want)
}

fn is_under(e: &ElementInfo, selector: &str) -> bool {
    is_inside(&e.path, selector)
}

pub fn element(rt: &Rt, selector: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| !e.exiting && is_at(e, selector))
}

/// The element keyed `key` inside `selector`, whatever keyed elements lie between them.
pub fn element_in(rt: &Rt, selector: &str, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| !e.exiting && e.key.as_deref() == Some(key) && is_under(e, selector))
}

pub fn rect(rt: &Rt, selector: &str) -> [f32; 4] {
    element(rt, selector)
        .unwrap_or_else(|| panic!("{selector} is not laid out"))
        .rect
}

/// Whether `r` lies wholly above the diff's viewport, scrolled out at its top.
pub fn is_above_diff(rt: &Rt, r: [f32; 4]) -> bool {
    r[1] + r[3] <= rect(rt, "diff")[1]
}

/// Wheels the diff down by `dy` points, with the pointer over its code.
pub fn wheel_diff(rt: &mut Rt, dy: f32) {
    let view = rect(rt, "diff");
    rt.wheel(view[0] + view[2] / 2.0, view[1] + view[3] - 40.0, -dy);
    settle(rt);
}

pub fn is_shown(rt: &Rt, selector: &str) -> bool {
    element(rt, selector).is_some()
}

pub fn texts(rt: &Rt, selector: &str) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter(|e| !e.exiting && is_under(e, selector))
        .filter_map(|e| e.text.or(e.label))
        .map(|t| as_read(&t))
        .collect()
}

/// Text as a person reads it, without the bidi isolates layout puts around some words.
fn as_read(text: &str) -> String {
    text.chars()
        .filter(|c| !('\u{2066}'..='\u{2069}').contains(c))
        .collect()
}

pub fn text(rt: &Rt, selector: &str) -> String {
    let all = texts(rt, selector);
    assert!(!all.is_empty(), "{selector} shows no text");
    all.join(" ")
}

pub fn holds(haystack: &str, needle: &str) -> bool {
    let squash = |s: &str| s.split_whitespace().collect::<String>();
    squash(haystack).contains(&squash(needle))
}

pub fn every_text(rt: &Rt) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| e.text.or(e.label))
        .map(|t| as_read(&t))
        .collect()
}

/// Scrolls `selector` into view and presses it; the press must land on it or its sticky-header copy.
pub fn tap(rt: &mut Rt, selector: &str) {
    press_at(rt, selector);
    settle(rt);
}

/// Presses `selector` where it is drawn now, then draws one frame: for what must show at once.
pub fn tap_now(rt: &mut Rt, selector: &str) {
    press_here(rt, selector);
    rt.frame(1.0 / 60.0);
}

fn press_at(rt: &mut Rt, selector: &str) {
    let target = selector.to_owned();
    rt.update(move |_, tx| tx.scroll_into_view(target));
    settle(rt);
    press_here(rt, selector);
}

fn press_here(rt: &mut Rt, selector: &str) {
    let el = element(rt, selector).unwrap_or_else(|| panic!("nothing to tap at {selector}"));
    let (x, y) = (el.rect[0] + el.rect[2] / 2.0, el.rect[1] + el.rect[3] / 2.0);
    let hit = rt
        .element_at_with(x, y, Pick::new().interactive(true))
        .unwrap_or_else(|| panic!("a press at {selector} ({x}, {y}) reaches nothing"));
    let key = selector.rsplit('/').next().unwrap();
    assert!(
        keyed_segments(hit.path()).contains(&key),
        "a press at {selector} ({x}, {y}) lands on {} instead",
        hit.path()
    );
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
}

/// The entries of the open `Select` keyed `select`, top to bottom.
pub fn options(rt: &Rt, select: &str) -> Vec<String> {
    let rows = (0..32).map(|i| option(select, i));
    let shown = rows.take_while(|row| is_shown(rt, row));
    shown.map(|row| texts(rt, &row).join(" ")).collect()
}

/// Opens the `Select` keyed `select` and picks the entry that reads `label`.
pub fn choose(rt: &mut Rt, select: &str, label: &str) {
    tap(rt, &format!("{select}-trigger"));
    let entries = options(rt, select);
    let at = entries.iter().position(|e| holds(e, label));
    let at = at.unwrap_or_else(|| panic!("{select} offers {entries:?}, not {label:?}"));
    tap(rt, &option(select, at));
}

fn option(select: &str, i: usize) -> String {
    format!("{select}-scroll-area/scroll/rows/option{i}")
}

pub fn press(rt: &mut Rt, letter: char) {
    rt.key(KeyEvent {
        key: Key::Text(letter.to_string()),
        mods: Mods::default(),
    });
    settle(rt);
}

pub fn press_key(rt: &mut Rt, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    settle(rt);
}

pub fn type_text(rt: &mut Rt, text: &str) {
    rt.key(KeyEvent {
        key: Key::Text(text.to_owned()),
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
}

/// ⌘ with `key`: one frame, so what the chord starts is seen before it can finish.
pub fn press_cmd(rt: &mut Rt, key: Key) {
    let mods = Mods {
        cmd: true,
        ..Mods::default()
    };
    rt.key(KeyEvent { key, mods });
    rt.frame(1.0 / 60.0);
}

/// Whether the element at `selector`, or one inside it, has keyboard focus.
pub fn is_focused(rt: &Rt, selector: &str) -> bool {
    rt.elements()
        .into_iter()
        .any(|e| !e.exiting && e.focused && is_under(&e, selector))
}

/// The paths of every element keyed `key`, wherever it is.
pub fn paths_of(rt: &Rt, key: &str) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter(|e| !e.exiting && e.key.as_deref() == Some(key))
        .map(|e| e.path)
        .collect()
}

pub fn is_inside(path: &str, selector: &str) -> bool {
    let want: Vec<&str> = selector.split('/').collect();
    keyed_segments(path)
        .windows(want.len())
        .any(|w| w == want.as_slice())
}

/// The thread the panel shows; a sent question's id is minted by the app.
pub fn panel_thread(rt: &mut Rt) -> String {
    with_state(rt, |s| match &s.review().panel {
        Some(Panel::Thread(id)) => id.clone(),
        _ => panic!("the panel shows no thread"),
    })
}

pub fn quit(rt: &mut Rt) {
    with_state(rt, State::quit);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Checked,
    Unchecked,
    Mixed,
}

/// Toggle and disabled states live only in the accessibility tree: take the node drawn where `selector` is.
fn a11y_states(rt: &Rt, selector: &str) -> Vec<Value> {
    let el = element(rt, selector).unwrap_or_else(|| panic!("{selector} is not shown"));
    let key = selector.rsplit('/').next().unwrap();
    let tree = rt.accessibility_json();
    let mut nodes = Vec::new();
    keyed_nodes(&tree, key, &mut nodes);
    let centre = |r: [f64; 4]| (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    let (ex, ey) = centre(el.rect.map(f64::from));
    let distance = |n: &Value| {
        let b: Vec<f64> = n["bounds"].as_array().map_or(vec![f64::MAX; 4], |b| {
            b.iter().map(|v| v.as_f64().unwrap_or(f64::MAX)).collect()
        });
        let (nx, ny) = centre([b[0], b[1], b[2], b[3]]);
        (nx - ex).abs() + (ny - ey).abs()
    };
    let node = nodes
        .into_iter()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .filter(|n| distance(n) < 4.0)
        .unwrap_or_else(|| panic!("no accessibility node keyed {key} where {selector} is drawn"));
    node["states"].as_array().cloned().unwrap_or_default()
}

pub fn tick(rt: &Rt, selector: &str) -> Tick {
    let states = a11y_states(rt, selector);
    let has = |s: &str| states.iter().any(|v| v == s);
    match (has("checked"), has("unchecked"), has("mixed")) {
        (true, false, false) => Tick::Checked,
        (false, true, false) => Tick::Unchecked,
        (false, false, true) => Tick::Mixed,
        _ => panic!("{selector} has no single toggle state: {states:?}"),
    }
}

pub fn is_disabled(rt: &Rt, selector: &str) -> bool {
    a11y_states(rt, selector).iter().any(|v| v == "disabled")
}

fn keyed_nodes<'a>(node: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    if node["key"] == key {
        out.push(node);
    }
    for child in node["children"].as_array().into_iter().flatten() {
        keyed_nodes(child, key, out);
    }
}

pub fn section_rows(rt: &Rt) -> Vec<String> {
    let mut rows: Vec<(f32, String)> = rt
        .elements()
        .into_iter()
        .filter(|e| !e.exiting && is_under(e, "sections"))
        .filter_map(|e| {
            let id = e.key.as_deref()?.strip_prefix("section-")?;
            (!id.starts_with("tick-")).then(|| (e.rect[1], id.to_owned()))
        })
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, id)| id).collect()
}

pub fn open_section(rt: &mut Rt, section_id: &str) {
    tap(rt, &format!("section-{section_id}"));
}

pub fn read_tick(file: usize) -> String {
    format!("df{file}/inner/read-{file}")
}

pub fn reveal_fragment(rt: &mut Rt, file: usize) {
    rt.update(|s, tx| s.review_mut().reader.diff.scroll_to_file(file, tx));
    settle(rt);
}

pub fn reveal_new_line(rt: &mut Rt, file: usize, line: u32) {
    rt.update(|s, tx| {
        let at = LineRef::new(Side::New, line);
        s.review_mut().reader.diff.scroll_to_line(file, at, tx);
    });
    settle(rt);
}

pub fn added_row(file: usize, line: u32) -> String {
    format!("df{file}.n{line}")
}

/// The diff row of a deleted or added line, as rune keys it.
pub fn changed_row(file: usize, at: LineRef) -> String {
    match at.side {
        Side::Old => format!("df{file}.o{}", at.line),
        Side::New => added_row(file, at.line),
    }
}

/// Drags down the line numbers from `from` to `to`, rune's gesture for selecting lines.
pub fn select_lines(rt: &mut Rt, file: usize, from: LineRef, to: LineRef) {
    rt.update(move |s, tx| s.review_mut().reader.diff.scroll_to_line(file, from, tx));
    settle(rt);
    let number = |rt: &Rt, at: LineRef| {
        let row = changed_row(file, at);
        let cell = if at.side == Side::Old { "no" } else { "nn" };
        let el = element_in(rt, &row, cell).unwrap_or_else(|| panic!("{row} is not laid out"));
        (el.rect[0] + el.rect[2] / 2.0, el.rect[1] + el.rect[3] / 2.0)
    };
    let (x, top) = number(rt, from);
    let bottom = number(rt, to).1;
    rt.pointer_down(x, top);
    rt.frame(1.0 / 60.0);
    for step in 1..=4 {
        rt.pointer_move(x, top + (bottom - top) * step as f32 / 4.0);
        rt.frame(1.0 / 60.0);
    }
    rt.pointer_up(x, bottom);
    settle(rt);
    let range = with_state(rt, |s| s.review().reader.diff.selection());
    let ends = range.map(|r| (r.file, r.start, r.end));
    assert!(
        ends == Some((file, from, to)) || ends == Some((file, to, from)),
        "the drag selected {range:?}"
    );
}

pub fn tick_fragment(rt: &mut Rt, file: usize) {
    reveal_fragment(rt, file);
    tap(rt, &read_tick(file));
}

/// Whether fragment `file` shows any row below its header; scrolls it into view first.
pub fn shows_lines(rt: &mut Rt, file: usize) -> bool {
    reveal_fragment(rt, file);
    let prefix = format!("df{file}.");
    rt.elements()
        .iter()
        .any(|e| !e.exiting && e.key.as_deref().is_some_and(|k| k.starts_with(&prefix)))
}

pub fn heading_path(rt: &Rt, file: usize) -> Option<String> {
    let row = format!("df{file}");
    let label = rt
        .elements()
        .into_iter()
        .filter(|e| !e.exiting && e.role == "heading" && is_under(e, &row))
        .find_map(|e| e.label)?;
    label.split(", ").next().map(str::to_owned)
}

pub fn fragment_paths(rt: &mut Rt) -> Vec<String> {
    let mut paths = Vec::new();
    for file in 0..64 {
        reveal_fragment(rt, file);
        let Some(path) = heading_path(rt, file) else {
            break;
        };
        paths.push(path);
    }
    paths
}
