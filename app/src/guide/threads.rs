use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::asks::{Ask, AskStatus};
use crate::schema::{Thread, ThreadMessageRole};

#[derive(Debug, PartialEq)]
pub enum Reply<'a> {
    Answer(&'a str),
    Unanswered,
    Queued,
    Answering {
        text: &'a str,
        activity: Option<&'a str>,
    },
    Failed(&'a str),
}

fn dir(guide_dir: &Path) -> PathBuf {
    guide_dir.join("threads")
}

fn read(path: &Path) -> Result<Thread, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// An unreadable file is skipped and named in the notice, never deleted.
pub fn load_threads(guide_dir: &Path) -> (BTreeMap<String, Thread>, Option<String>) {
    let mut threads = BTreeMap::new();
    let Ok(entries) = fs::read_dir(dir(guide_dir)) else {
        return (threads, None);
    };
    let mut bad = Vec::new();
    for path in entries.flatten().map(|e| e.path()) {
        let Some(id) = path
            .file_stem()
            .filter(|_| path.extension().is_some_and(|x| x == "json"))
            .and_then(|s| s.to_str())
        else {
            continue;
        };
        match read(&path) {
            Ok(thread) => {
                threads.insert(id.to_owned(), thread);
            }
            Err(_) => bad.push(path.display().to_string()),
        }
    }
    bad.sort();
    let notice =
        (!bad.is_empty()).then(|| format!("Threads not shown, unreadable: {}", bad.join(", ")));
    (threads, notice)
}

pub fn load_thread(guide_dir: &Path, id: &str) -> Option<Thread> {
    read(&dir(guide_dir).join(format!("{id}.json"))).ok()
}

pub fn is_saved(thread: Option<&Thread>, question: &str) -> bool {
    let last = thread.and_then(|t| t.messages.last());
    last.is_some_and(|m| m.role == ThreadMessageRole::User && m.text.as_str() == question)
}

pub fn exchanges<'a, P>(
    thread: Option<&'a Thread>,
    ask: Option<&'a Ask<P>>,
) -> Vec<(&'a str, Reply<'a>)> {
    let mut out: Vec<(&str, Reply)> = Vec::new();
    for message in thread.map_or(&[][..], |t| &t.messages) {
        match (message.role, out.last_mut()) {
            (ThreadMessageRole::Agent, Some((_, reply @ Reply::Unanswered))) => {
                *reply = Reply::Answer(message.text.as_str());
            }
            (ThreadMessageRole::Agent, _) => {}
            (ThreadMessageRole::User, _) => out.push((message.text.as_str(), Reply::Unanswered)),
        }
    }
    let Some(ask) = ask else {
        return out;
    };
    let reply = match &ask.status {
        AskStatus::Queued => Reply::Queued,
        AskStatus::Running(_) => Reply::Answering {
            text: &ask.text,
            activity: ask.activity.as_deref(),
        },
        AskStatus::Failed { message, .. } => Reply::Failed(message),
        AskStatus::Cancelled => Reply::Unanswered,
    };
    // The core saves the question once the session starts, so the file may already end with it.
    if let Some(last) = out
        .last_mut()
        .filter(|(q, r)| *r == Reply::Unanswered && *q == ask.question)
    {
        last.1 = reply;
    } else {
        out.push((&ask.question, reply));
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::{Reply, exchanges};
    use crate::asks::{Ask, AskStatus, ThreadKey};
    use crate::schema::{ErrorCode, Thread};

    fn thread(messages: &[(&str, &str)]) -> Thread {
        let messages: Vec<_> = messages
            .iter()
            .map(|(role, text)| json!({ "role": role, "text": text, "at": "2026-12-01T10:00:00Z" }))
            .collect();
        serde_json::from_value(json!({
            "id": "t-1", "sectionId": "s", "lines": [], "origin": null, "provider": "claude",
            "guideSessionId": "g", "sessionId": "f", "createdAt": "2026-12-01T10:00:00Z",
            "messages": messages,
        }))
        .unwrap()
    }

    fn ask(question: &str, status: AskStatus<()>) -> Ask<()> {
        let key = ThreadKey {
            guide_dir: PathBuf::from("/g"),
            id: "t-1".into(),
        };
        let mut ask = Ask::new(key, "s".into(), Vec::new(), question.into());
        ask.status = status;
        ask
    }

    #[test]
    fn a_trailing_question_is_unanswered() {
        let t = thread(&[("user", "why?"), ("agent", "because"), ("user", "and?")]);
        assert_eq!(
            exchanges::<()>(Some(&t), None),
            vec![
                ("why?", Reply::Answer("because")),
                ("and?", Reply::Unanswered)
            ]
        );
    }

    #[test]
    fn a_live_ask_follows_the_threads_exchanges() {
        let t = thread(&[("user", "why?"), ("agent", "because")]);
        let mut running = ask("and?", AskStatus::Running(()));
        running.text = "so far".into();
        assert_eq!(
            exchanges(Some(&t), Some(&running)),
            vec![
                ("why?", Reply::Answer("because")),
                (
                    "and?",
                    Reply::Answering {
                        text: "so far",
                        activity: None
                    }
                )
            ]
        );
        assert_eq!(
            exchanges(None, Some(&ask("first", AskStatus::Queued))),
            vec![("first", Reply::Queued)]
        );
    }

    #[test]
    fn a_failed_ask_whose_question_the_file_holds_shows_it_once() {
        let t = thread(&[("user", "why?"), ("agent", "because"), ("user", "and?")]);
        let failed = AskStatus::Failed {
            code: ErrorCode::Agent,
            message: "claude exited 1".into(),
        };
        assert_eq!(
            exchanges(Some(&t), Some(&ask("and?", failed))),
            vec![
                ("why?", Reply::Answer("because")),
                ("and?", Reply::Failed("claude exited 1"))
            ]
        );
    }
}
