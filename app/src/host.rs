use crate::home::RowId;
use crate::schema::{ChangeSource, RepoHost};

pub struct Words {
    pub name: &'static str,
    pub auto_on: &'static str,
    pub auto_help: &'static str,
}

const GITHUB: Words = Words {
    name: "GitHub",
    auto_on: "Auto-merge on",
    auto_help: "Merges when checks pass",
};

const AZURE: Words = Words {
    name: "Azure DevOps",
    auto_on: "Auto-complete on",
    auto_help: "Completes when policies pass",
};

pub fn words(host: RepoHost) -> &'static Words {
    match host {
        RepoHost::Github => &GITHUB,
        RepoHost::Azure => &AZURE,
    }
}

pub fn name(host: RepoHost) -> &'static str {
    words(host).name
}

/// A branch range reads as GitHub's, as every guide did before Azure; a worktree is on no host.
pub fn of(source: &ChangeSource) -> Option<RepoHost> {
    match source {
        ChangeSource::Pr { host, .. } => Some(*host),
        ChangeSource::Branch { .. } => Some(RepoHost::Github),
        ChangeSource::Worktree { .. } => None,
    }
}

pub fn place(source: &ChangeSource) -> String {
    match of(source) {
        Some(host) => format!("on {}", name(host)),
        None => "in your worktree".to_owned(),
    }
}

pub fn of_row(id: &RowId) -> RepoHost {
    let host = id.0.split_once('/').and_then(|(host, _)| host.parse().ok());
    host.unwrap_or(RepoHost::Github)
}

pub fn repo_label(source: &ChangeSource) -> String {
    match source {
        ChangeSource::Pr { host, repo, .. } => label(*host, repo),
        ChangeSource::Branch { repo, .. } | ChangeSource::Worktree { repo, .. } => repo.to_string(),
    }
}

pub fn label(host: RepoHost, repo: &str) -> String {
    match host {
        RepoHost::Github => repo.to_owned(),
        RepoHost::Azure => {
            let decoded = repo.split('/').skip(1).map(|segment| {
                let bytes = decode(segment).unwrap_or_else(|| segment.as_bytes().to_vec());
                String::from_utf8_lossy(&bytes).into_owned()
            });
            decoded.collect::<Vec<_>>().join("/")
        }
    }
}

pub fn readable(key: &str) -> String {
    match key.split_once(':') {
        Some(("azure", repo)) => label(RepoHost::Azure, repo),
        Some(("github", repo)) => repo.to_owned(),
        _ => key.to_owned(),
    }
}

/// The core's segment rule: decoded, lower-cased, then every byte outside `[a-z0-9._-]` as upper-case `%XX`.
pub fn key_segment(name: &str) -> Option<String> {
    let decoded = String::from_utf8(decode(name)?).ok()?.to_lowercase();
    if decoded.is_empty() {
        return None;
    }
    let encoded = decoded.bytes().map(|b| match b {
        b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-' => char::from(b).to_string(),
        _ => format!("%{b:02X}"),
    });
    Some(encoded.collect())
}

pub fn repo_segment(repo: &str) -> String {
    let mut segment = String::new();
    let mut in_run = false;
    for ch in repo.replace('/', "__").chars() {
        let kept = ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-');
        if kept || !in_run {
            segment.push(if kept { ch } else { '-' });
        }
        in_run = !kept;
    }
    segment
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&b, tail)) = rest.split_first() {
        if b != b'%' {
            bytes.push(b);
            rest = tail;
            continue;
        }
        let hex = std::str::from_utf8(tail.get(..2)?).ok()?;
        bytes.push(u8::from_str_radix(hex, 16).ok()?);
        rest = &tail[2..];
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::{key_segment, label, readable, repo_segment};
    use crate::schema::RepoHost;

    #[test]
    fn an_azure_key_reads_as_its_project_and_repository_decoded() {
        for (key, shown) in [
            (
                "azure:contoso/my%20project%20%28old%29/web-app",
                "my project (old)/web-app",
            ),
            ("azure:contoso/o%27brien%27s/api.v2", "o'brien's/api.v2"),
            ("azure:contoso/caf%C3%A9/caf%C3%A9", "café/café"),
            (
                "azure:contoso/haystack%20%28web%29/web",
                "haystack (web)/web",
            ),
        ] {
            assert_eq!(readable(key), shown, "{key}");
        }
        assert_eq!(
            label(RepoHost::Azure, "contoso/haystack%20%28web%29/web"),
            "haystack (web)/web"
        );
    }

    #[test]
    fn a_github_key_reads_as_owner_and_repo() {
        assert_eq!(readable("github:acme/tools"), "acme/tools");
        assert_eq!(readable("acme/tools"), "acme/tools");
        assert_eq!(
            label(RepoHost::Github, "acme/widgets.js"),
            "acme/widgets.js"
        );
    }

    #[test]
    fn every_spelling_of_a_name_gives_one_segment() {
        for name in [
            "My Project (Old)",
            "my%20project%20(old)",
            "MY%20PROJECT%20%28old%29",
        ] {
            assert_eq!(
                key_segment(name).as_deref(),
                Some("my%20project%20%28old%29"),
                "{name}"
            );
        }
        assert_eq!(key_segment("Caf%c3%a9").as_deref(), Some("caf%C3%A9"));
        assert_eq!(key_segment("CAF%C3%89").as_deref(), Some("caf%C3%A9"));
        for bad in ["", "%", "%2", "%zz", "%C3"] {
            assert_eq!(key_segment(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_directory_name_replaces_slashes_and_runs_of_other_bytes() {
        assert_eq!(repo_segment("acme/widgets.js"), "acme__widgets.js");
        assert_eq!(repo_segment("o/a-%20b"), "o__a--20b");
        assert_eq!(
            repo_segment("contoso/my%20project%20%28old%29/web-app"),
            "contoso__my-20project-20-28old-29__web-app"
        );
    }
}
