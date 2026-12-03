use super::RowId;
use crate::host::{key_segment, repo_segment};
use crate::schema::RepoHost;

const GITHUB: &str = "https://github.com/";
const AZURE: &str = "https://dev.azure.com/";

/// A pull request as the core keys it: `repo` is `owner/repo` on GitHub, `org/project/repo` on Azure DevOps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pull {
    pub host: RepoHost,
    pub repo: String,
    pub number: u64,
}

impl Pull {
    pub fn id(&self) -> RowId {
        let (host, segment, n) = (self.host, repo_segment(&self.repo), self.number);
        RowId(format!("{host}/{segment}/pr-{n}"))
    }

    pub fn url(&self) -> String {
        let (repo, n) = (&self.repo, self.number);
        match self.host {
            RepoHost::Github => format!("{GITHUB}{repo}/pull/{n}"),
            RepoHost::Azure => {
                let mut parts = repo.splitn(3, '/');
                let (org, project, name) = (parts.next(), parts.next(), parts.next());
                let [org, project, name] = [org, project, name].map(Option::unwrap_or_default);
                format!("{AZURE}{org}/{project}/_git/{name}/pullrequest/{n}")
            }
        }
    }
}

pub fn parse_target(text: &str) -> Option<(RowId, String)> {
    let pull = parse_pull(text)?;
    Some((pull.id(), pull.url()))
}

/// GitHub's URL or `o/r#n`, lower-cased as GitHub ignores case; of Azure DevOps' forms, only the long one.
pub fn parse_pull(text: &str) -> Option<Pull> {
    let text = text.trim();
    match strip_prefix_ignoring_case(text, "https://") {
        Some(rest) if !text.starts_with(GITHUB) => azure(rest),
        _ => github(text),
    }
}

fn github(text: &str) -> Option<Pull> {
    let (owner, repo, number) = match text.strip_prefix(GITHUB) {
        Some(path) => from_url(path)?,
        None => from_short(text)?,
    };
    if !is_name(owner) || !is_name(repo) {
        return None;
    }
    let repo = format!("{owner}/{repo}").to_ascii_lowercase();
    Some(Pull {
        host: RepoHost::Github,
        repo,
        number: number_of(number)?,
    })
}

fn azure(rest: &str) -> Option<Pull> {
    let (authority, path) = rest.split_once('/')?;
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    if !host.eq_ignore_ascii_case("dev.azure.com") {
        return None;
    }
    let path = path.split(['?', '#']).next()?;
    let mut parts = path.split('/');
    let mut next = || parts.next();
    let (org, project, git, name, pull, number) =
        (next()?, next()?, next()?, next()?, next()?, next()?);
    if !git.eq_ignore_ascii_case("_git") || !pull.eq_ignore_ascii_case("pullrequest") {
        return None;
    }
    let segments = [org, project, name].map(key_segment);
    let [Some(org), Some(project), Some(name)] = segments else {
        return None;
    };
    Some(Pull {
        host: RepoHost::Azure,
        repo: format!("{org}/{project}/{name}"),
        number: number_of(number)?,
    })
}

fn strip_prefix_ignoring_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

fn number_of(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u64>().ok().filter(|&n| n > 0)
}

fn from_url(path: &str) -> Option<(&str, &str, &str)> {
    let path = path.split(['?', '#']).next()?;
    let mut parts = path.split('/');
    let (owner, repo, pull, number) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    (pull == "pull").then_some((owner, repo, number))
}

fn from_short(text: &str) -> Option<(&str, &str, &str)> {
    let (path, number) = text.split_once('#')?;
    let (owner, repo) = path.split_once('/')?;
    Some((owner, repo, number))
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

#[cfg(test)]
mod tests {
    use super::parse_target;
    use crate::schema::RepoHost;

    fn parsed(text: &str) -> Option<(String, String)> {
        parse_target(text).map(|(id, url)| (id.0, url))
    }

    fn widgets(number: u64) -> Option<(String, String)> {
        Some((
            format!("github/acme__widgets.js/pr-{number}"),
            format!("https://github.com/acme/widgets.js/pull/{number}"),
        ))
    }

    #[test]
    fn a_pull_request_url_gives_its_row_and_canonical_url() {
        assert_eq!(
            parsed("https://github.com/acme/widgets.js/pull/41"),
            widgets(41)
        );
        assert_eq!(
            parsed("  https://github.com/acme/widgets.js/pull/41\n"),
            widgets(41)
        );
    }

    #[test]
    fn a_url_with_a_trailing_path_query_or_anchor_names_the_same_pr() {
        for text in [
            "https://github.com/acme/widgets.js/pull/41/",
            "https://github.com/acme/widgets.js/pull/41/files",
            "https://github.com/acme/widgets.js/pull/41/commits/0123abc",
            "https://github.com/acme/widgets.js/pull/41?w=1",
            "https://github.com/acme/widgets.js/pull/41#discussion_r1",
        ] {
            assert_eq!(parsed(text), widgets(41), "{text}");
        }
    }

    #[test]
    fn the_short_form_gives_the_same_row_and_url() {
        assert_eq!(parsed("acme/widgets.js#41"), widgets(41));
        assert_eq!(parsed("acme/widgets.js#041"), widgets(41));
    }

    #[test]
    fn owner_and_repo_are_lower_cased_as_github_ignores_their_case() {
        assert_eq!(parsed("Acme/Widgets.JS#41"), widgets(41));
        assert_eq!(
            parsed("https://github.com/ACME/widgets.js/pull/41"),
            widgets(41)
        );
    }

    #[test]
    fn anything_else_is_not_a_pull_request() {
        for text in [
            "",
            "not a pr",
            "acme/widgets.js",
            "acme#41",
            "acme/widgets.js#",
            "acme/widgets.js#0",
            "acme/widgets.js#41x",
            "acme/widgets.js#41 extra",
            "acme/widgets/js#41",
            "acme /widgets.js#41",
            "/widgets.js#41",
            "https://github.com/acme/widgets.js/issues/41",
            "https://github.com/acme/widgets.js/pull/",
            "https://github.com/acme/widgets.js/pull/41x",
            "https://github.com/acme/pull/41",
            "https://gitlab.com/acme/widgets.js/pull/41",
            "http://github.com/acme/widgets.js/pull/41",
            "https://github.com.evil.example/acme/widgets.js/pull/41",
        ] {
            assert_eq!(parsed(text), None, "{text:?}");
        }
    }

    #[test]
    fn an_azure_url_gives_the_core_s_key_and_row_id() {
        for (text, repo, id) in [
            (
                "https://dev.azure.com/Contoso/My%20Project%20(Old)/_git/Web-App/pullrequest/42?_a=files",
                "contoso/my%20project%20%28old%29/web-app",
                "azure/contoso__my-20project-20-28old-29__web-app/pr-42",
            ),
            (
                "https://dev.azure.com/contoso/O'Brien's/_git/API.v2/pullrequest/7",
                "contoso/o%27brien%27s/api.v2",
                "azure/contoso__o-27brien-27s__api.v2/pr-7",
            ),
            (
                "https://dev.azure.com/contoso/Caf%C3%A9/_git/Caf%c3%a9/pullrequest/7",
                "contoso/caf%C3%A9/caf%C3%A9",
                "azure/contoso__caf-C3-A9__caf-C3-A9/pr-7",
            ),
        ] {
            let pull = super::parse_pull(text).expect(text);
            assert_eq!(
                (pull.host, pull.repo.as_str()),
                (RepoHost::Azure, repo),
                "{text}"
            );
            assert_eq!(pull.id().0, id, "{text}");
        }
    }

    #[test]
    fn an_azure_url_s_canonical_form_is_built_from_the_key() {
        let haystack = Some((
            "azure/contoso__haystack-20-28web-29__web/pr-42".to_owned(),
            "https://dev.azure.com/contoso/haystack%20%28web%29/_git/web/pullrequest/42".to_owned(),
        ));
        for text in [
            "https://dev.azure.com/contoso/Haystack%20(Web)/_git/web/pullrequest/42",
            "https://dev.azure.com/contoso/haystack%20%28web%29/_git/web/pullrequest/42/",
            "https://Contoso@dev.azure.com/contoso/Haystack%20(Web)/_git/web/pullrequest/42#c",
            "  https://DEV.AZURE.COM/contoso/Haystack%20(Web)/_git/web/pullrequest/042/files\n",
        ] {
            assert_eq!(parsed(text), haystack, "{text}");
        }
    }

    #[test]
    fn azure_s_other_forms_are_not_a_target() {
        for text in [
            "https://contoso.visualstudio.com/My%20Project/_git/Web-App/pullrequest/42",
            "https://dev.azure.com/contoso/_git/Web-App/pullrequest/42",
            "http://dev.azure.com/contoso/p/_git/r/pullrequest/42",
            "https://dev.azure.com.evil.example/contoso/p/_git/r/pullrequest/42",
            "https://dev.azure.com@evil.example/contoso/p/_git/r/pullrequest/42",
            "https://dev.azure.com/contoso/p/_git/r",
            "https://dev.azure.com/contoso/p/_git/r/pullrequest/",
            "https://dev.azure.com/contoso/p/_git/r/pullrequest/0",
            "https://dev.azure.com/contoso/p/_git/r/pullrequest/4x",
            "https://dev.azure.com/contoso/p/_git/r/pullrequests/42",
            "https://dev.azure.com/contoso/p%zz/_git/r/pullrequest/42",
            "https://dev.azure.com/contoso/%C3/_git/r/pullrequest/42",
            "contoso/p/r#42",
        ] {
            assert_eq!(parsed(text), None, "{text:?}");
        }
    }
}
