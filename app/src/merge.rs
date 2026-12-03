use std::fs;
use std::io;
use std::path::Path;

use rune::Waker;
use serde::de::DeserializeOwned;

use crate::process::{Cicerone, Job, Line, Process};
use crate::schema::{
    AutoMergeRecord, ErrorCode, MergeMethod, MergeOptions, MergeRecord, WarningCode,
};
use crate::submit::{Ended, drain_events, exit_message, not_started, not_understood, spawn};

pub const METHODS: [(MergeMethod, &str); 3] = [
    (MergeMethod::Merge, "A merge commit"),
    (MergeMethod::Squash, "Squash and merge"),
    (MergeMethod::Rebase, "Rebase and merge"),
];

pub enum Asked<P = Job> {
    Asking(P),
    Known(Box<MergeOptions>),
    Failed(String),
}

pub enum Merged {
    Now(MergeRecord),
    AutoOn(AutoMergeRecord),
    AutoOff,
    NotOurs(String),
}

pub enum Merging<P = Job> {
    Idle,
    Running(P, Option<String>),
    Failed { code: ErrorCode, message: String },
    Done(Merged),
}

impl<P: Process> Asked<P> {
    pub fn start(guide_dir: &Path, cicerone: &Cicerone, waker: &Waker) -> Asked<P> {
        let guide = guide_dir.to_string_lossy();
        let args = ["merge", &guide, "--check", "--json"];
        match P::spawn(cicerone, &args, None, waker.clone()) {
            Ok(job) => Asked::Asking(job),
            Err(why) => Asked::Failed(not_started(cicerone, &why)),
        }
    }

    pub fn drain(&mut self) -> bool {
        let Asked::Asking(job) = self else {
            return false;
        };
        let Some(line) = job.drain().into_iter().next() else {
            return false;
        };
        *self = match line {
            Line::Out(text) => match serde_json::from_str(&text) {
                Ok(options) => Asked::Known(options),
                Err(_) => Asked::Failed(not_understood(&text)),
            },
            Line::Exit { code, stderr_tail } => {
                Asked::Failed(exit_message(code, core_message(&stderr_tail)))
            }
        };
        true
    }
}

impl<P: Process> Merging<P> {
    pub fn start(
        guide_dir: &Path,
        method: MergeMethod,
        auto: bool,
        delete_branch: bool,
        cicerone: &Cicerone,
        waker: &Waker,
    ) -> Merging<P> {
        let guide = guide_dir.to_string_lossy();
        let method = format!("--method={method}");
        let mut args = vec!["merge", &guide, &method];
        if auto {
            args.push("--auto");
        } else if delete_branch {
            args.push("--delete-branch");
        }
        args.push("--events");
        Merging::run(&args, cicerone, waker)
    }

    pub fn cancel_auto(guide_dir: &Path, cicerone: &Cicerone, waker: &Waker) -> Merging<P> {
        let guide = guide_dir.to_string_lossy();
        Merging::run(
            &["merge", &guide, "--cancel-auto", "--events"],
            cicerone,
            waker,
        )
    }

    fn run(args: &[&str], cicerone: &Cicerone, waker: &Waker) -> Merging<P> {
        match spawn(args, cicerone, waker) {
            Ok(job) => Merging::Running(job, None),
            Err((code, message)) => Merging::Failed { code, message },
        }
    }

    /// A cancel that found another's auto-merge left it on ends as that, not as off, even when `done` comes in a later drain.
    pub fn drain(&mut self, warnings: &mut Vec<String>) -> bool {
        let Merging::Running(job, not_ours) = self else {
            return false;
        };
        let ended = drain_events(job, &mut |code, message| match code {
            WarningCode::BranchNotDeleted => warnings.push(message),
            WarningCode::AutoMergeNotOurs => *not_ours = Some(message),
            _ => {}
        });
        let Some(ended) = ended else {
            return false;
        };
        *self = match (ended, not_ours.take()) {
            (Ended::Done { .. }, Some(warning)) => Merging::Done(Merged::NotOurs(warning)),
            (Ended::Done { guide_dir, .. }, None) => settle(Path::new(&guide_dir)),
            (Ended::Failed { code, message }, _) => Merging::Failed { code, message },
        };
        true
    }

    pub fn is_live(&self) -> bool {
        matches!(self, Merging::Running(..))
    }
}

fn settle<P>(guide_dir: &Path) -> Merging<P> {
    let change_dir = guide_dir.parent().unwrap_or(guide_dir);
    let merged = read(&guide_dir.join("merge.json")).and_then(|now| match now {
        Some(record) => Ok(Merged::Now(record)),
        None => read(&change_dir.join("auto-merge.json"))
            .map(|on| on.map_or(Merged::AutoOff, Merged::AutoOn)),
    });
    match merged {
        Ok(merged) => Merging::Done(merged),
        Err(message) => Merging::Failed {
            code: ErrorCode::Internal,
            message,
        },
    }
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(format!("{} could not be read: {why}", path.display())),
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|why| format!("{} could not be read: {why}", path.display()))
}

/// Without `--events` the core's error is its last stderr line, after a stack trace for an internal one.
fn core_message(stderr: &str) -> &str {
    let last = stderr.lines().rev().map(str::trim).find(|l| !l.is_empty());
    let last = last.unwrap_or_default();
    last.strip_prefix("error: ").unwrap_or(last)
}

pub fn merged(guide_dir: &Path) -> Option<MergeRecord> {
    read(&guide_dir.join("merge.json")).ok().flatten()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::submit::fake::{Fake, cicerone, exit, last, out, send, spawns, waker};

    const HEAD: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    const MERGE_SHA: &str = "9f8e7d6c5b4a39281706f5e4d3c2b1a098765432";

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("cicerone-merge-{}-{name}", std::process::id()))
            .join(HEAD);
        let _ = fs::remove_dir_all(dir.parent().unwrap());
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn done(guide_dir: &Path) -> Line {
        out(&format!(
            r#"{{"kind":"done","guideDir":"{}","headSha":"{HEAD}","threadId":null,"reviewUrl":null}}"#,
            guide_dir.display()
        ))
    }

    fn options(offer: &str) -> String {
        format!(
            r#"{{"state":"open","offer":"{offer}","autoMerge":null,"headSha":"{HEAD}","headRef":"feature/singleton","baseRef":"main","methods":["merge","squash"],"deletesBranch":false,"canDeleteBranch":true,"mergedBy":null,"mergedAt":null,"blocks":[],"cautions":[]}}"#
        )
    }

    fn asked(asked: &Asked<Fake>) -> String {
        match asked {
            Asked::Asking(_) => "asking".to_owned(),
            Asked::Known(o) => format!("known {} {:?}", o.offer, o.methods),
            Asked::Failed(why) => format!("failed {why}"),
        }
    }

    fn merging(merging: &Merging<Fake>) -> String {
        match merging {
            Merging::Idle => "idle".to_owned(),
            Merging::Running(..) => "running".to_owned(),
            Merging::Failed { code, message } => format!("failed {code}: {message}"),
            Merging::Done(Merged::Now(r)) => format!("merged {} {}", r.method, r.sha.as_str()),
            Merging::Done(Merged::AutoOn(r)) => {
                format!("auto-on {} {}", r.method, r.commit_id.as_str())
            }
            Merging::Done(Merged::AutoOff) => "auto-off".to_owned(),
            Merging::Done(Merged::NotOurs(why)) => format!("not ours: {why}"),
        }
    }

    fn start(guide_dir: &Path, auto: bool, delete_branch: bool) -> Merging<Fake> {
        let method = MergeMethod::Squash;
        Merging::start(
            guide_dir,
            method,
            auto,
            delete_branch,
            &cicerone("c"),
            &waker(),
        )
    }

    #[test]
    fn asking_reads_the_check_line_or_the_cores_last_error_line() {
        let guide_dir = Path::new("/g/a");
        let mut check = Asked::<Fake>::start(guide_dir, &cicerone("c"), &waker());
        assert_eq!(last().borrow().args, ["merge", "/g/a", "--check", "--json"]);
        assert!(!check.drain());
        send(vec![out(&options("auto-merge")), exit(0, "")]);
        assert!(check.drain());
        assert_eq!(asked(&check), "known auto-merge [Merge, Squash]");

        let mut check = Asked::<Fake>::start(guide_dir, &cicerone("c"), &waker());
        let stack =
            "Error: boom\n    at x (merge.js:1)\nerror: gh is not signed in; run gh auth login\n";
        send(vec![exit(3, stack)]);
        assert!(check.drain());
        assert_eq!(
            asked(&check),
            "failed gh is not signed in; run gh auth login"
        );

        let mut check = Asked::<Fake>::start(guide_dir, &cicerone("c"), &waker());
        send(vec![out("{\"state\":"), exit(0, "")]);
        assert!(check.drain());
        assert!(
            asked(&check).contains("does not understand"),
            "{}",
            asked(&check)
        );

        let check = Asked::<Fake>::start(guide_dir, &cicerone("missing"), &waker());
        assert!(asked(&check).starts_with("failed could not start missing"));
    }

    #[test]
    fn a_merge_sends_the_method_and_the_branch_only_without_auto() {
        let guide_dir = Path::new("/g/a");
        start(guide_dir, false, true);
        let args = last().borrow().args.clone();
        let want = [
            "merge",
            "/g/a",
            "--method=squash",
            "--delete-branch",
            "--events",
        ];
        assert_eq!(args, want);
        start(guide_dir, true, true);
        let args = last().borrow().args.clone();
        assert_eq!(
            args,
            ["merge", "/g/a", "--method=squash", "--auto", "--events"]
        );
        Merging::<Fake>::cancel_auto(guide_dir, &cicerone("c"), &waker());
        let args = last().borrow().args.clone();
        assert_eq!(args, ["merge", "/g/a", "--cancel-auto", "--events"]);
    }

    #[test]
    fn done_reads_merge_json_and_keeps_only_the_branch_warning() {
        let guide_dir = scratch("now");
        let record = format!(
            r#"{{"sha":"{MERGE_SHA}","commitId":"{HEAD}","method":"squash","baseRef":"main","headRef":"feature/singleton","branchDeleted":false,"at":"2026-12-02T21:42:00.000Z"}}"#
        );
        fs::write(guide_dir.join("merge.json"), record).unwrap();
        let mut merge = start(&guide_dir, false, true);
        let mut warnings = Vec::new();
        let kept =
            r#"{"kind":"warning","code":"branch-not-deleted","message":"Reference update failed"}"#;
        let dropped = r#"{"kind":"warning","code":"draft-not-posted","message":"d-1"}"#;
        let progress = r#"{"kind":"progress","stage":"merge","message":"merging"}"#;
        send(vec![out(progress), out(kept), out(dropped)]);
        assert!(!merge.drain(&mut warnings));
        assert_eq!(merging(&merge), "running");
        send(vec![done(&guide_dir), exit(0, "")]);
        assert!(merge.drain(&mut warnings));
        assert_eq!(merging(&merge), format!("merged squash {MERGE_SHA}"));
        assert_eq!(warnings, ["Reference update failed"]);
        assert_eq!(merged(&guide_dir).unwrap().sha.as_str(), MERGE_SHA);
    }

    #[test]
    fn done_after_auto_reads_auto_merge_json_and_after_a_cancel_neither() {
        let guide_dir = scratch("auto");
        let record =
            format!(r#"{{"commitId":"{HEAD}","method":"squash","at":"2026-12-02T21:42:00.000Z"}}"#);
        let record_path = guide_dir.parent().unwrap().join("auto-merge.json");
        fs::write(&record_path, record).unwrap();
        let mut merge = start(&guide_dir, true, false);
        send(vec![done(&guide_dir)]);
        assert!(merge.drain(&mut Vec::new()));
        assert_eq!(merging(&merge), format!("auto-on squash {HEAD}"));

        fs::remove_file(&record_path).unwrap();
        let mut cancel = Merging::<Fake>::cancel_auto(&guide_dir, &cicerone("c"), &waker());
        send(vec![done(&guide_dir)]);
        assert!(cancel.drain(&mut Vec::new()));
        assert_eq!(merging(&cancel), "auto-off");
        assert!(merged(&guide_dir).is_none());
    }

    #[test]
    fn a_cancel_that_finds_anothers_auto_merge_says_it_was_left_on() {
        let guide_dir = scratch("others");
        let warning = r#"{"kind":"warning","code":"auto-merge-not-ours","message":"the auto-merge on GitHub is not the one Cicerone enabled (it was enabled by octocat at 2026-12-02T22:10:00Z); it is left on"}"#;
        let mut cancel = Merging::<Fake>::cancel_auto(&guide_dir, &cicerone("c"), &waker());
        let mut warnings = Vec::new();
        send(vec![out(warning), done(&guide_dir), exit(0, "")]);
        assert!(cancel.drain(&mut warnings));
        assert!(
            merging(&cancel).starts_with("not ours: the auto-merge on GitHub is not the one"),
            "{}",
            merging(&cancel)
        );
        assert!(warnings.is_empty());

        let mut cancel = Merging::<Fake>::cancel_auto(&guide_dir, &cicerone("c"), &waker());
        send(vec![out(warning)]);
        assert!(!cancel.drain(&mut warnings));
        send(vec![done(&guide_dir), exit(0, "")]);
        assert!(cancel.drain(&mut warnings));
        assert!(
            merging(&cancel).starts_with("not ours: "),
            "{}",
            merging(&cancel)
        );
    }

    #[test]
    fn a_merge_that_exits_without_an_event_or_cannot_start_fails() {
        let guide_dir = Path::new("/g/a");
        let mut merge = start(guide_dir, false, false);
        send(vec![exit(1, "node: out of memory\n")]);
        assert!(merge.drain(&mut Vec::new()));
        assert_eq!(merging(&merge), "failed internal: node: out of memory");

        let error = r#"{"kind":"error","code":"stale-guide","message":"the pull request has new commits; update the guide, then merge"}"#;
        let mut merge = start(guide_dir, false, false);
        send(vec![out(error), exit(8, "")]);
        assert!(merge.drain(&mut Vec::new()));
        assert!(
            merging(&merge).starts_with("failed stale-guide: the pull request has new commits")
        );

        let spawned = spawns();
        let merge = Merging::<Fake>::start(
            guide_dir,
            MergeMethod::Merge,
            false,
            false,
            &cicerone("missing"),
            &waker(),
        );
        assert_eq!(spawns(), spawned);
        assert!(merging(&merge).starts_with("failed prerequisite: could not start missing"));
    }
}
