use std::borrow::Cow;

use serde_json::json;

use super::{Home, ReadProgress, RowId, Tab, matches};
use crate::schema::{ChangeSource, HomeRow, HomeRowListsItem, Stack};

pub const NOT_LISTED: &str = "Not in your lists";

/// A layer as one tab draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub id: RowId,
    /// The parent layer's name, or None for the stack's bottom.
    pub on: Option<String>,
    pub first: bool,
    pub last: bool,
    pub next: bool,
    pub tags: Vec<&'static str>,
}

/// A stack as one tab draws it: the header's words and its layers, bottom first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub id: String,
    pub chain: String,
    pub repo: String,
    pub reviewed: usize,
    pub layers: Vec<Layer>,
}

impl Home {
    /// The tab's stacks: each with a layer the tab holds and, while filtering, a layer that matches.
    pub fn stacks(&self) -> Vec<Shown> {
        let Some(data) = &self.data else {
            return Vec::new();
        };
        let needle = self.filter.text.trim().to_lowercase();
        let mut shown = Vec::new();
        for stack in &data.stacks {
            let rows = self.layer_rows(stack);
            if rows.len() != stack.layers.len() {
                continue;
            }
            let held = rows.iter().any(|row| self.tab.holds(row));
            if held && rows.iter().any(|row| matches(row, &needle)) {
                shown.push(self.shown(stack, &rows));
            }
        }
        shown
    }

    /// The rows outside the tab's stacks, group by group.
    pub fn ordinary(&self) -> Vec<&HomeRow> {
        let stacked: Vec<RowId> = self
            .stacks()
            .into_iter()
            .flat_map(|s| s.layers.into_iter().map(|l| l.id))
            .collect();
        let mut rows = self.listed();
        rows.retain(|row| !stacked.iter().any(|id| id.0 == row.id.as_str()));
        rows
    }

    fn layer_rows(&self, stack: &Stack) -> Vec<&HomeRow> {
        let ids = stack.layers.iter().map(|l| RowId(l.row_id.to_string()));
        ids.filter_map(|id| self.row(&id)).collect()
    }

    fn shown(&self, stack: &Stack, rows: &[&HomeRow]) -> Shown {
        let names = names(rows);
        let name_of = |id: &str| {
            let at = rows.iter().position(|row| row.id.as_str() == id);
            at.map(|i| names[i].clone())
        };
        let reviewed: Vec<bool> = rows
            .iter()
            .map(|row| reviewed(row, self.progress.get(&RowId(row.id.to_string()))))
            .collect();
        let next = reviewed.iter().position(|done| !done);
        let last = rows.len() - 1;
        let layers = stack
            .layers
            .iter()
            .zip(rows)
            .enumerate()
            .map(|(i, (layer, row))| Layer {
                id: RowId(row.id.to_string()),
                on: layer.parent_row_id.as_ref().and_then(|p| name_of(p)),
                first: i == 0,
                last: i == last,
                next: next == Some(i),
                tags: tags(self.tab, row),
            })
            .collect();
        Shown {
            id: stack.id.to_string(),
            chain: chain(stack, &names),
            repo: crate::host::repo_label(&rows[0].source),
            reviewed: reviewed.iter().filter(|done| **done).count(),
            layers,
        }
    }
}

/// Read to the end, review posted or feedback copied, at the layer's current head (decision 10).
pub fn reviewed(row: &HomeRow, progress: Option<&ReadProgress>) -> bool {
    let row = subject(row);
    let Some(guide) = &row.guide else {
        return false;
    };
    let current = row
        .head_sha
        .as_ref()
        .is_none_or(|head| head.as_str() == guide.head_sha.as_str());
    let read = progress.is_some_and(|p| p.total > 0 && p.read == p.total);
    current && (read || guide.review.is_some() || guide.feedback.is_some())
}

/// The list tags of a layer that isn't in the tab's list; the Local chip already names a worktree.
pub fn tags(tab: Tab, row: &HomeRow) -> Vec<&'static str> {
    if tab.holds(row) {
        return Vec::new();
    }
    if row.lists.is_empty() {
        return vec![NOT_LISTED];
    }
    let tag = |list: &HomeRowListsItem| match list {
        HomeRowListsItem::ReviewRequested => Some("Review requested"),
        HomeRowListsItem::Mine => Some("Mine"),
        HomeRowListsItem::Watched => Some("Watched"),
        HomeRowListsItem::Local => None,
    };
    row.lists.iter().filter_map(tag).collect()
}

/// A joined PR and worktree with only the worktree's guide reads as that guide.
pub fn subject(row: &HomeRow) -> Cow<'_, HomeRow> {
    let (None, Some(local), ChangeSource::Pr { host, repo, .. }) =
        (&row.guide, &row.local, &row.source)
    else {
        return Cow::Borrowed(row);
    };
    let Some(guide) = &local.guide else {
        return Cow::Borrowed(row);
    };
    let base = match &local.parent {
        Some(parent) => json!({ "kind": "stacked", "branch": parent.branch, "sha": parent.sha }),
        None => json!({ "kind": "main", "ref": local.default_ref }),
    };
    let mut value = serde_json::to_value(row).unwrap_or_default();
    value["guide"] = serde_json::to_value(guide).unwrap_or_default();
    // The listing keeps no worktree head on a joined row, so the guide's own head can't be called stale.
    value["headSha"] = serde_json::Value::Null;
    value["source"] = json!({
        "kind": "worktree",
        "repo": format!("{host}:{}", repo.as_str()),
        "branch": row.branches.as_ref().map(|b| b.head.to_string()),
        "path": local.path,
        "base": base,
    });
    serde_json::from_value(value).map_or(Cow::Borrowed(row), Cow::Owned)
}

/// Each layer's name in the header: "#412", or the branch with the prefix the stack's branches share cut to "…".
fn names(rows: &[&HomeRow]) -> Vec<String> {
    let branches: Vec<&str> = rows.iter().filter_map(|row| branch(row)).collect();
    let cut = shared_prefix(&branches);
    rows.iter()
        .map(|row| match (&row.source, branch(row)) {
            (ChangeSource::Pr { number, .. }, _) => format!("#{number}"),
            (_, Some(b)) if cut > 0 => format!("…{}", &b[cut..]),
            (_, Some(b)) => b.to_owned(),
            (_, None) => row.title.clone(),
        })
        .collect()
}

fn branch(row: &HomeRow) -> Option<&str> {
    match &row.source {
        ChangeSource::Worktree { branch, .. } => branch.as_deref().map(|b| b.as_str()),
        ChangeSource::Pr { .. } | ChangeSource::Branch { .. } => None,
    }
}

/// Up to the last separator two or more branches share, so each keeps the separator before its own part.
fn shared_prefix(branches: &[&str]) -> usize {
    let [first, rest @ ..] = branches else {
        return 0;
    };
    if rest.is_empty() {
        return 0;
    }
    let common = rest.iter().fold(first.len(), |len, b| {
        let same = first.bytes().zip(b.bytes()).take_while(|(x, y)| x == y);
        len.min(same.count())
    });
    let shortest = branches.iter().map(|b| b.len()).min().unwrap_or(0);
    let separator = first[..common.min(shortest)]
        .rfind(['/', '-', '_'])
        .filter(|at| *at + 1 < shortest);
    separator.unwrap_or(0)
}

/// The header's chain: all of it up to three layers, else the first two, "…" and the last; a tree is its root and children.
fn chain(stack: &Stack, names: &[String]) -> String {
    let layers = &stack.layers;
    let root = layers[0].row_id.as_str();
    let children: Vec<&str> = layers
        .iter()
        .enumerate()
        .filter(|(_, l)| l.parent_row_id.as_deref().map(|p| p.as_str()) == Some(root))
        .map(|(i, _)| names[i].as_str())
        .collect();
    let branched = layers.iter().any(|l| {
        let parent = l.parent_row_id.as_deref().map(|p| p.as_str());
        layers
            .iter()
            .filter(|o| o.parent_row_id.as_deref().map(|p| p.as_str()) == parent)
            .count()
            > 1
    });
    if branched {
        return format!("{} → {}", names[0], children.join(", "));
    }
    match names {
        [a, b, _, .., last] if names.len() > 3 => format!("{a} → {b} → … → {last}"),
        _ => names.join(" → "),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{NOT_LISTED, chain, names, reviewed, shared_prefix, subject, tags};
    use crate::home::{Home, ReadProgress, RowId, Tab};
    use crate::schema::{ChangeSource, HomeData, HomeRow, Stack};

    const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const MOVED: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn guide(dir: &str) -> Value {
        json!({
            "dir": dir, "headSha": HEAD, "generatedAt": "2026-12-01T09:00:00Z",
            "provider": "claude", "model": "opus", "sectionCount": 2, "criteriaMet": 0,
            "criteriaTotal": 0, "commitsBehind": null, "review": null
        })
    }

    fn pr(number: u64, lists: Value, with_guide: bool) -> Value {
        let id = format!("github/acme__tools/pr-{number}");
        json!({
            "id": id,
            "source": {
                "kind": "pr", "host": "github", "repo": "acme/tools", "number": number,
                "url": format!("https://github.com/acme/tools/pull/{number}")
            },
            "title": format!("Change {number}"), "author": "sam", "updatedAt": null,
            "isDraft": false, "state": "open", "headSha": HEAD, "files": null,
            "additions": null, "deletions": null, "checks": null, "conflicts": null,
            "ticketKey": null, "lists": lists,
            "branches": { "base": "main", "head": format!("feature/{number}"), "headRepo": "acme/tools" },
            "guide": if with_guide { guide(&format!("/guides/{id}/{HEAD}")) } else { Value::Null }
        })
    }

    fn worktree(branch: &str, lists: Value) -> Value {
        json!({
            "id": format!("local/github-acme__tools/wt-{}", branch.replace('/', "%2F")),
            "source": {
                "kind": "worktree", "repo": "github:acme/tools", "branch": branch,
                "path": format!("/wt/{branch}"), "base": { "kind": "main", "ref": "origin/main" }
            },
            "title": branch, "author": null, "updatedAt": null, "isDraft": false,
            "state": "unchecked", "headSha": HEAD, "files": null, "additions": null,
            "deletions": null, "checks": null, "conflicts": null, "ticketKey": null,
            "lists": lists, "guide": null,
            "local": {
                "path": format!("/wt/{branch}"), "uncommittedFiles": 0, "parent": null,
                "commits": null, "defaultRef": "origin/main", "stackMoved": false, "problem": null
            }
        })
    }

    fn stack(layers: &[(&Value, Option<&Value>)]) -> Value {
        let id = |row: &Value| row["id"].as_str().unwrap().to_owned();
        let mut depth = std::collections::BTreeMap::new();
        let layers: Vec<Value> = layers
            .iter()
            .map(|(row, parent)| {
                let d = parent.map_or(0, |p| depth[&id(p)] + 1);
                depth.insert(id(row), d);
                json!({ "rowId": id(row), "parentRowId": parent.map(id), "depth": d })
            })
            .collect();
        json!({ "id": format!("stack/{}", layers[0]["rowId"].as_str().unwrap()), "repo": "github:acme/tools", "layers": layers })
    }

    fn home(rows: Vec<Value>, stacks: Vec<Value>, tab: Tab) -> Home {
        let status = json!({ "fetchedAt": null, "problem": null });
        let data = json!({
            "rows": rows, "stacks": stacks,
            "lists": { "review-requested": status, "mine": status, "watched": status },
            "watchedRepos": []
        });
        Home {
            data: Some(serde_json::from_value::<HomeData>(data).unwrap()),
            tab,
            ..Home::default()
        }
    }

    fn row(value: &Value) -> HomeRow {
        serde_json::from_value(value.clone()).unwrap()
    }

    fn ids(rows: &[&HomeRow]) -> Vec<String> {
        rows.iter().map(|r| r.id.to_string()).collect()
    }

    const ALL: ReadProgress = ReadProgress {
        read: 4,
        total: 4,
        drafts: 0,
        changed_read: None,
    };

    #[test]
    fn a_stack_shows_whole_and_first_in_each_tab_that_holds_a_layer() {
        let (bottom, middle) = (
            pr(1, json!([]), true),
            pr(2, json!(["review-requested"]), false),
        );
        let (top, apart) = (
            pr(3, json!(["watched"]), false),
            pr(9, json!(["review-requested"]), false),
        );
        let rows = vec![apart.clone(), top.clone(), middle.clone(), bottom.clone()];
        let stacks = vec![stack(&[
            (&bottom, None),
            (&middle, Some(&bottom)),
            (&top, Some(&middle)),
        ])];
        let ids_in = |tab: Tab| ids(&home(rows.clone(), stacks.clone(), tab).visible());
        let pr_ids = |ns: &[u64]| -> Vec<String> {
            ns.iter()
                .map(|n| format!("github/acme__tools/pr-{n}"))
                .collect()
        };

        assert_eq!(ids_in(Tab::ReviewRequested), pr_ids(&[1, 2, 3, 9]));
        assert_eq!(ids_in(Tab::Watched), pr_ids(&[1, 2, 3]));
        assert_eq!(
            ids_in(Tab::Guides),
            pr_ids(&[1, 2, 3]),
            "a layer with a guide"
        );
        assert!(ids_in(Tab::Mine).is_empty());

        let mut filtered = home(rows.clone(), stacks.clone(), Tab::ReviewRequested);
        filtered.filter.text = "change 3".into();
        assert_eq!(
            ids(&filtered.visible()),
            pr_ids(&[1, 2, 3]),
            "any layer matches"
        );
        filtered.filter.text = "change 9".into();
        assert_eq!(ids(&filtered.visible()), pr_ids(&[9]));
    }

    #[test]
    fn the_next_layer_is_the_first_not_reviewed_at_its_head() {
        let mut posted = pr(1, json!([]), true);
        posted["guide"]["review"] =
            json!({ "verdict": "approve", "at": "2026-12-01T21:40:00Z", "url": "https://x/1" });
        let read = pr(2, json!(["review-requested"]), true);
        let mut copied = pr(3, json!([]), true);
        copied["guide"]["feedback"] = json!({ "at": "2026-12-01T21:40:00Z" });
        let mut pushed = pr(4, json!([]), true);
        pushed["headSha"] = MOVED.into();
        let mut stale_post = posted.clone();
        stale_post["headSha"] = MOVED.into();

        assert!(reviewed(&row(&posted), None));
        assert!(reviewed(&row(&read), Some(&ALL)));
        assert!(!reviewed(
            &row(&read),
            Some(&ReadProgress { read: 3, ..ALL })
        ));
        assert!(reviewed(&row(&copied), None));
        assert!(!reviewed(&row(&pushed), Some(&ALL)), "new commits since");
        assert!(!reviewed(&row(&stale_post), None));

        let rows = vec![posted.clone(), read.clone(), copied.clone(), pushed.clone()];
        let layers = [
            (&posted, None),
            (&read, Some(&posted)),
            (&copied, Some(&read)),
            (&pushed, Some(&copied)),
        ];
        let mut h = home(rows, vec![stack(&layers)], Tab::ReviewRequested);
        h.progress
            .insert(RowId("github/acme__tools/pr-2".into()), ALL);
        let shown = &h.stacks()[0];

        assert_eq!(shown.reviewed, 3);
        let next: Vec<bool> = shown.layers.iter().map(|l| l.next).collect();
        assert_eq!(next, [false, false, false, true]);
        let on: Vec<Option<&str>> = shown.layers.iter().map(|l| l.on.as_deref()).collect();
        assert_eq!(on, [None, Some("#1"), Some("#2"), Some("#3")]);
    }

    #[test]
    fn the_chain_shortens_past_three_layers_and_names_a_tree_by_its_root() {
        let rows: Vec<Value> = (1..=5).map(|n| pr(n, json!([]), false)).collect();
        let named = |n: usize| -> Vec<String> { (1..=n).map(|i| format!("#{i}")).collect() };
        let chain_of = |layers: &[(&Value, Option<&Value>)], n: usize| {
            let s: Stack = serde_json::from_value(stack(layers)).unwrap();
            chain(&s, &named(n))
        };
        let line: Vec<(&Value, Option<&Value>)> = (0..5)
            .map(|i| (&rows[i], i.checked_sub(1).map(|p| &rows[p])))
            .collect();

        assert_eq!(chain_of(&line[..3], 3), "#1 → #2 → #3");
        assert_eq!(chain_of(&line, 5), "#1 → #2 → … → #5");
        let tree = [
            (&rows[0], None),
            (&rows[1], Some(&rows[0])),
            (&rows[2], Some(&rows[0])),
        ];
        assert_eq!(chain_of(&tree, 3), "#1 → #2, #3");
    }

    #[test]
    fn worktree_names_lose_the_prefix_they_share() {
        let a = worktree("feature/local-worktrees-shapes", json!(["local"]));
        let b = worktree("feature/local-worktrees-ui", json!(["local"]));
        let lone = worktree("agent/hay-430-token-metrics", json!(["local"]));
        let rows = [row(&a), row(&b), row(&pr(1, json!([]), false)), row(&lone)];

        let shared = names(&[&rows[0], &rows[1]]);
        assert_eq!(shared, ["…-shapes", "…-ui"]);
        assert_eq!(
            names(&[&rows[2], &rows[3]]),
            ["#1", "agent/hay-430-token-metrics"]
        );
        assert_eq!(
            shared_prefix(&["feature/a", "feature/ab"]),
            7,
            "never the whole name"
        );
    }

    #[test]
    fn a_layer_out_of_the_tab_s_list_carries_its_lists_or_not_in_your_lists() {
        let pulled = row(&pr(1, json!([]), false));
        let watched = row(&pr(2, json!(["mine", "watched"]), false));
        let local = row(&worktree("feature/a", json!(["local"])));

        assert_eq!(tags(Tab::ReviewRequested, &pulled), [NOT_LISTED]);
        assert_eq!(tags(Tab::ReviewRequested, &watched), ["Mine", "Watched"]);
        assert!(tags(Tab::Watched, &watched).is_empty());
        assert!(
            tags(Tab::ReviewRequested, &local).is_empty(),
            "the Local chip says it"
        );
    }

    #[test]
    fn a_joined_row_with_only_the_worktree_guide_reads_as_that_guide() {
        let mut joined = pr(4, json!(["mine"]), false);
        let local = worktree("feature/4", json!([]))["local"].clone();
        joined["local"] = local;
        joined["local"]["guide"] = guide("/guides/local/github-acme__tools/wt-feature%2F4/a");
        joined["headSha"] = MOVED.into();
        let bare = row(&pr(5, json!([]), false));

        let shown = subject(&row(&joined)).into_owned();

        let dir = shown.guide.as_ref().map(|g| g.dir.to_string());
        assert_eq!(
            dir.as_deref(),
            Some("/guides/local/github-acme__tools/wt-feature%2F4/a")
        );
        assert!(matches!(shown.source, ChangeSource::Worktree { .. }));
        assert_eq!(shown.head_sha, None, "the worktree's head isn't on the row");
        assert!(subject(&bare).guide.is_none());
    }
}
