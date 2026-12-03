use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use rune_kit::diff::{FileDiff, LineKind, LineRef, Side, parse};
use serde::de::DeserializeOwned;

use super::context::FileContext;
use super::highlight::{Heads, highlighter, read_heads};
use super::loaded::{FragmentView, Loaded, SectionRef};
use super::{LoadError, Paths};
use crate::schema::{ChangeSet, FragmentSet, Guide, Ticket, ToolSection};

pub fn load(paths: Paths) -> Result<Loaded, LoadError> {
    let dir = &paths.guide_dir;
    let guide_path = dir.join("guide.json");
    let fragments_path = dir.join("fragments.json");
    let change_path = dir.join("change.json");
    let guide: Guide = read_json(&guide_path)?;
    let set: FragmentSet = read_json(&fragments_path)?;
    let change: ChangeSet = read_json(&change_path)?;
    let ticket = match read_json::<Ticket>(&dir.join("ticket.json")) {
        Err(LoadError::Missing { .. }) => None,
        ticket => Some(ticket?),
    };

    let head = dir.file_name().and_then(|name| name.to_str());
    let heads = [
        (&guide_path, guide.change_head.as_str()),
        (&fragments_path, set.change_head.as_str()),
        (&change_path, change.head_sha.as_str()),
    ];
    if let Some((path, _)) = heads.into_iter().find(|(_, h)| Some(*h) != head) {
        return Err(LoadError::HeadMismatch { path: path.clone() });
    }

    let invalid = |why: String| LoadError::Invalid {
        path: fragments_path.clone(),
        why,
    };
    let index = |id: &str| guide.sections.iter().position(|s| s.id.as_str() == id);
    let mut sections: Vec<Vec<FragmentView>> = guide.sections.iter().map(|_| Vec::new()).collect();
    let mut tools: [Vec<FragmentView>; 2] = Default::default();
    for fragment in set.fragments {
        let id = fragment.section_id.as_str();
        let key = fragment.key.as_str();
        let list = match index(id) {
            Some(i) => &mut sections[i],
            None => match ToolSection::from_id(id) {
                Some(tool) => &mut tools[tool as usize],
                None => {
                    return Err(invalid(format!(
                        "fragment {key} is in section {id}, which the guide does not have"
                    )));
                }
            },
        };
        let mut diffs = parse(&fragment.patch);
        if diffs.len() != 1 {
            return Err(invalid(format!(
                "the patch of fragment {key} holds {} files, not one",
                diffs.len()
            )));
        }
        list.push(FragmentView {
            diff: diffs.remove(0),
            fragment,
            windows: Vec::new(),
        });
    }

    let order = |ids: &[String], name: &str| {
        let indices: Option<Vec<usize>> = ids.iter().map(|id| index(id)).collect();
        let is_permutation = indices.as_ref().is_some_and(|indices| {
            let mut sorted = indices.clone();
            sorted.sort_unstable();
            sorted.into_iter().eq(0..guide.sections.len())
        });
        let Some(indices) = indices.filter(|_| is_permutation) else {
            return Err(LoadError::Invalid {
                path: guide_path.clone(),
                why: format!("order.{name} does not list every section exactly once"),
            });
        };
        let tools = ToolSection::ALL
            .into_iter()
            .filter(|&tool| !tools[tool as usize].is_empty());
        Ok(indices
            .into_iter()
            .map(SectionRef::Guide)
            .chain(tools.map(SectionRef::Tool))
            .collect::<Vec<_>>())
    };
    let consumers_first = order(&guide.order.consumers_first, "consumersFirst")?;
    let definitions_first = order(&guide.order.definitions_first, "definitionsFirst")?;

    let heads = read_heads(&change, Path::new(guide.session.worktree.as_str()));
    let highlighter = highlighter(&change, heads.as_ref());
    let contexts = contexts(&change, heads.as_ref(), &sections, &tools);
    for view in sections.iter_mut().chain(tools.iter_mut()).flatten() {
        if let Some(context) = contexts.get(view.fragment.path.as_str()) {
            view.windows = context.windows(&view.diff);
        }
    }
    let mut loaded = Loaded {
        contexts,
        highlighter,
        guide,
        change,
        ticket,
        sections,
        tools,
        consumers_first,
        definitions_first,
        custom: Vec::new(),
    };
    loaded.index_custom();
    Ok(loaded)
}

fn contexts(
    change: &ChangeSet,
    heads: Option<&Heads>,
    sections: &[Vec<FragmentView>],
    tools: &[Vec<FragmentView>; 2],
) -> HashMap<String, FileContext> {
    let guides = sections
        .iter()
        .enumerate()
        .map(|(i, s)| (SectionRef::Guide(i), s));
    let tools = ToolSection::ALL.map(|t| (SectionRef::Tool(t), &tools[t as usize]));
    let mut owners: HashMap<(&str, Side, u32), SectionRef> = HashMap::new();
    for (section, views) in guides.chain(tools) {
        for view in views {
            for at in changed(&view.diff) {
                owners.insert((view.fragment.path.as_str(), at.side, at.line), section);
            }
        }
    }
    let files = change
        .files
        .iter()
        .filter(|f| !f.is_binary && !f.hunks.is_empty());
    files
        .map(|file| {
            let path = file.path.as_str();
            let head = heads.and_then(|h| h.get(path)).map(Vec::as_slice);
            let owner = |at: LineRef| owners.get(&(path, at.side, at.line)).copied();
            (path.to_owned(), FileContext::new(&file.hunks, head, owner))
        })
        .collect()
}

fn changed(diff: &FileDiff) -> impl Iterator<Item = LineRef> + '_ {
    let lines = diff.hunks.iter().flat_map(|h| &h.lines);
    lines.filter_map(|l| match (l.kind, l.old, l.new) {
        (LineKind::Added, _, Some(n)) => Some(LineRef::new(Side::New, n)),
        (LineKind::Removed, Some(n), _) => Some(LineRef::new(Side::Old, n)),
        _ => None,
    })
}

pub(super) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, LoadError> {
    let invalid = |why: String| LoadError::Invalid {
        path: path.to_path_buf(),
        why,
    };
    let text = fs::read_to_string(path).map_err(|e| match e.kind() {
        ErrorKind::NotFound => LoadError::Missing {
            path: path.to_path_buf(),
        },
        _ => invalid(e.to_string()),
    })?;
    serde_json::from_str(&text).map_err(|e| invalid(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::super::{LoadError, sample};
    use super::load;

    #[test]
    fn a_fragment_set_for_another_head_is_refused() {
        let paths = sample::write("head-mismatch");
        let fragments = paths.guide_dir.join("fragments.json");
        sample::edit(&fragments, |v| v["changeHead"] = "f".repeat(40).into());
        let error = load(paths).err().unwrap();
        assert!(matches!(error, LoadError::HeadMismatch { path } if path == fragments));
    }

    #[test]
    fn a_fragment_for_a_section_the_guide_does_not_have_is_refused() {
        let paths = sample::write("unknown-section");
        let fragments = paths.guide_dir.join("fragments.json");
        sample::edit(&fragments, |v| {
            v["fragments"][2]["sectionId"] = "gone".into()
        });
        let error = load(paths).err().unwrap();
        assert!(matches!(error, LoadError::Invalid { path, .. } if path == fragments));
    }
}
