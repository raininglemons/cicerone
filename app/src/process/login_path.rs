use std::env;
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const MARK: &[u8] = b"__CICERONE_PATH__";
const WAIT: Duration = Duration::from_secs(5);

/// The `PATH` the user's login shell sets up, read once at launch; `None` when the shell fails or is slow.
pub fn login_path() -> Option<OsString> {
    let shell = env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
    path_from(&shell, WAIT)
}

#[allow(clippy::disallowed_methods)]
fn path_from(shell: &OsStr, wait: Duration) -> Option<OsString> {
    let mark = String::from_utf8_lossy(MARK);
    let print = format!("printf '%s%s%s' {mark} \"$PATH\" {mark}");
    // Its own process group, so an interactive shell never takes over the terminal that started the app.
    let mut child = Command::new(shell)
        .args(["-l", "-i", "-c", &print])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    // Stops at the second mark: a job the profile starts in the background can hold stdout open.
    thread::spawn(move || {
        let mut out = Vec::new();
        let mut chunk = [0; 4096];
        while let Ok(n @ 1..) = stdout.read(&mut chunk) {
            out.extend_from_slice(&chunk[..n]);
            if let Some(path) = path_in(&out) {
                tx.send(path.to_vec()).ok();
                return;
            }
        }
    });
    let path = rx.recv_timeout(wait).ok();
    child.kill().ok();
    child.wait().ok();
    path.map(OsString::from_vec)
}

fn path_in(out: &[u8]) -> Option<&[u8]> {
    let start = find(out, MARK)? + MARK.len();
    let end = start + find(&out[start..], MARK)?;
    (end > start).then_some(&out[start..end])
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Instant;

    fn marked(path: &str) -> Vec<u8> {
        [
            b"Welcome \xff!\n".as_slice(),
            MARK,
            path.as_bytes(),
            MARK,
            b"\nbye",
        ]
        .concat()
    }

    #[test]
    fn the_path_is_read_between_the_marks_whatever_the_profile_prints() {
        let out = marked("/opt/homebrew/bin:/usr/bin");
        assert_eq!(
            path_in(&out),
            Some(b"/opt/homebrew/bin:/usr/bin".as_slice())
        );
    }

    #[test]
    fn an_empty_or_unmarked_answer_is_no_path() {
        assert_eq!(path_in(&marked("")), None);
        assert_eq!(path_in(b"no marks"), None);
    }

    #[test]
    fn a_background_job_holding_stdout_does_not_hold_up_the_path() {
        let dir = env::temp_dir().join(format!("cicerone-login-path-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let shell = dir.join("shell");
        fs::write(
            &shell,
            "#!/bin/sh\nsleep 30 &\nPATH=/from/profile\neval \"$4\"\n",
        )
        .unwrap();
        fs::set_permissions(&shell, fs::Permissions::from_mode(0o755)).unwrap();

        let started = Instant::now();
        let path = path_from(shell.as_os_str(), Duration::from_secs(10));
        assert_eq!(path, Some(OsString::from("/from/profile")));
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
    }
}
