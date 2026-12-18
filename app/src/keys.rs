use rune::{Key, KeyEvent, Tx};

use crate::guide::SectionRef;
use crate::home::{Home, RowId};
use crate::state::{Panel, Phase, Review, Screen, State};
use crate::view::home::row_key;

enum Command {
    Section { forward: bool },
    Fragment { forward: bool },
    ToggleRead,
    Ask,
    Draft,
    Overview { escape: bool },
}

// No focus check: a text field takes letters, arrows, Return and Escape before on_key.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.is_command(',') {
        if s.settings.open {
            s.close_settings();
        } else {
            s.open_settings(None);
        }
        return true;
    }
    if s.settings.open {
        let plain = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt);
        if plain && matches!(ev.key, Key::Escape) {
            s.close_settings();
            return true;
        }
        return false;
    }
    match s.phase {
        Phase::Home => home_key(s, ev, tx),
        Phase::Ready(_) if ev.is_command('[') => {
            // Only the open Review drops what a post or copy sent from drafts.json, so it stays until that ends.
            if !s.is_posting() && !s.is_merging() && !s.is_copying() {
                s.go_home(tx);
            }
            true
        }
        Phase::Ready(_) => review_key(s, ev, tx),
        _ => false,
    }
}

fn home_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.is_command('l') {
        let paste = &mut s.home.paste;
        paste.set_selection(0, paste.text.len());
        tx.focus("pr-input", true);
        return true;
    }
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return false;
    }
    match &ev.key {
        Key::Up => step(s, false, tx),
        Key::Down => step(s, true, tx),
        Key::Enter => act_chosen(s, tx),
        Key::Text(text) if text == "/" => {
            tx.focus("filter", true);
            true
        }
        _ => false,
    }
}

pub fn filter_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return false;
    }
    match ev.key {
        Key::Up => step(s, false, tx),
        Key::Down => step(s, true, tx),
        _ => false,
    }
}

/// Runs the action of the selected row, or of the first one when the selection is filtered out.
pub fn act_chosen(s: &mut State, tx: &mut Tx) -> bool {
    let Some(id) = chosen(&s.home) else {
        return false;
    };
    s.home.selected = Some(id.clone());
    s.act(&id, tx);
    true
}

fn chosen(home: &Home) -> Option<RowId> {
    let visible = home.visible();
    let selected = home
        .selected
        .as_ref()
        .filter(|id| visible.iter().any(|row| row.id.as_str() == id.0));
    let first = || visible.first().map(|row| RowId(row.id.as_str().to_owned()));
    selected.cloned().or_else(first)
}

fn step(s: &mut State, forward: bool, tx: &mut Tx) -> bool {
    let ids: Vec<&str> = s.home.visible().iter().map(|row| row.id.as_str()).collect();
    let at = s
        .home
        .selected
        .as_ref()
        .and_then(|id| ids.iter().position(|&row| row == id.0));
    let Some(next) = next_row(at, ids.len(), forward) else {
        return false;
    };
    let id = ids[next].to_owned();
    tx.scroll_into_view(row_key(&id));
    s.home.selected = Some(RowId(id));
    true
}

fn next_row(at: Option<usize>, len: usize, forward: bool) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(match (at, forward) {
        (None, true) => 0,
        (None, false) => last,
        (Some(i), true) => (i + 1).min(last),
        (Some(i), false) => i.saturating_sub(1),
    })
}

fn review_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.is_command('.') {
        let open = matches!(&s.phase, Phase::Ready(r) if matches!(r.panel, Some(Panel::Thread(_))));
        s.stop();
        return open;
    }
    let Some(command) = command(ev) else {
        return false;
    };
    let Phase::Ready(review) = &mut s.phase else {
        return false;
    };
    let reading = review.screen == Screen::Reader;
    match command {
        Command::Section { forward } => {
            let at = reading.then_some(review.reader.at);
            let Some(next) = neighbour(review.sections(), at, forward) else {
                return false;
            };
            review.open(next, tx);
            true
        }
        Command::Fragment { forward } => reading && review.reader.diff.next_file(forward, tx),
        Command::ToggleRead => reading && toggle_read(review, tx),
        Command::Ask => {
            s.ask(tx);
            reading
        }
        Command::Draft => {
            s.draft(tx);
            reading
        }
        Command::Overview { escape: true } if reading && review.panel.is_some() => {
            review.panel = None;
            true
        }
        Command::Overview { .. } if reading && review.reader.diff.selection().is_some() => {
            review.reader.diff.set_selection(None);
            true
        }
        Command::Overview { .. } => {
            review.screen = Screen::Overview;
            reading
        }
    }
}

fn command(ev: &KeyEvent) -> Option<Command> {
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return None;
    }
    let text = match &ev.key {
        Key::Escape => return Some(Command::Overview { escape: true }),
        Key::Text(text) => text.as_str(),
        _ => return None,
    };
    match text {
        "j" | "J" => Some(Command::Section { forward: true }),
        "k" | "K" => Some(Command::Section { forward: false }),
        "]" => Some(Command::Fragment { forward: true }),
        "[" => Some(Command::Fragment { forward: false }),
        "x" | "X" => Some(Command::ToggleRead),
        "a" | "A" => Some(Command::Ask),
        "c" | "C" => Some(Command::Draft),
        "o" | "O" => Some(Command::Overview { escape: false }),
        _ => None,
    }
}

fn neighbour(order: &[SectionRef], at: Option<SectionRef>, forward: bool) -> Option<SectionRef> {
    let Some(at) = at else {
        return order.first().copied().filter(|_| forward);
    };
    let index = order.iter().position(|&section| section == at)?;
    let next = if forward {
        index + 1
    } else {
        index.checked_sub(1)?
    };
    order.get(next).copied()
}

fn toggle_read(review: &mut Review, tx: &mut Tx) -> bool {
    let file = review.reader.diff.visible_file();
    let Some(view) = review.guide.fragments(review.reader.at).get(file) else {
        return false;
    };
    let read = !review.is_read(&view.fragment);
    review.set_fragment_read(file, read);
    if !read {
        return true;
    }
    let fragments = review.guide.fragments(review.reader.at);
    let unread = (file + 1..fragments.len()).find(|&i| !review.is_read(&fragments[i].fragment));
    if let Some(next) = unread {
        review.reader.diff.scroll_to_file(next, tx);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDER: [SectionRef; 3] = [
        SectionRef::Guide(2),
        SectionRef::Guide(0),
        SectionRef::Guide(1),
    ];

    #[test]
    fn steps_through_the_displayed_order() {
        let middle = Some(SectionRef::Guide(0));
        assert_eq!(neighbour(&ORDER, middle, true), Some(SectionRef::Guide(1)));
        assert_eq!(neighbour(&ORDER, middle, false), Some(SectionRef::Guide(2)));
    }

    #[test]
    fn stops_at_either_end() {
        assert_eq!(neighbour(&ORDER, Some(SectionRef::Guide(1)), true), None);
        assert_eq!(neighbour(&ORDER, Some(SectionRef::Guide(2)), false), None);
    }

    #[test]
    fn from_the_overview_only_forward_opens_the_first() {
        assert_eq!(neighbour(&ORDER, None, true), Some(SectionRef::Guide(2)));
        assert_eq!(neighbour(&ORDER, None, false), None);
    }
}
