use super::RowId;

const GITHUB: &str = "https://github.com/";

/// `https://github.com/<o>/<r>/pull/<n>[/…]` or `<o>/<r>#<n>`: the row id (`github/<o>__<r>/pr-<n>`, as the core keys it) and canonical URL, lower-cased as GitHub ignores case.
pub fn parse_target(text: &str) -> Option<(RowId, String)> {
    let text = text.trim();
    let (owner, repo, number) = match text.strip_prefix(GITHUB) {
        Some(path) => from_url(path)?,
        None => from_short(text)?,
    };
    if !is_name(owner) || !is_name(repo) || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = number.parse::<u64>().ok().filter(|&n| n > 0)?;
    let (owner, repo) = (owner.to_ascii_lowercase(), repo.to_ascii_lowercase());
    Some((
        RowId(format!("github/{owner}__{repo}/pr-{number}")),
        format!("{GITHUB}{owner}/{repo}/pull/{number}"),
    ))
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
}
