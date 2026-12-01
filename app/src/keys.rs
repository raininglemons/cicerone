use rune::{Key, KeyEvent, Tx};

use crate::guide::SectionRef;
use crate::state::{Phase, Review, Screen, State};

enum Command {
    Section { forward: bool },
    Fragment { forward: bool },
    ToggleRead,
    FoldHeader,
    Overview,
}

// No focus check: a text field takes letters and Escape before on_key, and a clicked tick keeps focus.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Phase::Ready(review) = &mut s.phase else {
        return false;
    };
    let Some(command) = command(ev) else {
        return false;
    };
    let reading = review.screen == Screen::Reader;
    match command {
        Command::Section { forward } => {
            let at = reading.then_some(review.reader.at);
            let Some(next) = neighbour(review.guide.order(review.strategy), at, forward) else {
                return false;
            };
            review.open(next, tx);
            true
        }
        Command::Fragment { forward } => reading && review.reader.diff.next_file(forward, tx),
        Command::ToggleRead => reading && toggle_read(review, tx),
        Command::FoldHeader => {
            if reading {
                review.toggle_header_fold();
            }
            reading
        }
        Command::Overview if reading && review.reader.diff.selection().is_some() => {
            review.reader.diff.set_selection(None);
            true
        }
        Command::Overview => {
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
        Key::Escape => return Some(Command::Overview),
        Key::Text(text) => text.as_str(),
        _ => return None,
    };
    match text {
        "j" | "J" => Some(Command::Section { forward: true }),
        "k" | "K" => Some(Command::Section { forward: false }),
        "]" => Some(Command::Fragment { forward: true }),
        "[" => Some(Command::Fragment { forward: false }),
        "x" | "X" => Some(Command::ToggleRead),
        "h" | "H" => Some(Command::FoldHeader),
        "o" | "O" => Some(Command::Overview),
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
