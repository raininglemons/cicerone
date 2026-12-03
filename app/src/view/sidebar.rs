use rune::{Cx, El, Tx, col, row, text};
use rune_kit::{Kit, SegmentedControl, Sidebar, SidebarRow};

use crate::components::{pill, ring};
use crate::guide::SectionRef;
use crate::orders::OrderChoice;
use crate::schema::{SectionRole, Strategy, TicketCheckVerdict};
use crate::state::{Review, Screen, State};
use crate::theme;

const STRATEGIES: [Strategy; 2] = [Strategy::ConsumersFirst, Strategy::DefinitionsFirst];

pub fn sidebar(review: &Review, k: &Kit, _cx: &mut Cx<State>) -> El {
    let rows = review
        .sections()
        .iter()
        .enumerate()
        .map(|(i, &section)| section_row(review, section, i + 1, k));
    let mut list = Sidebar::new()
        .label("Sections")
        .inset(12.0)
        .header_padding(14.0, 6.0)
        .header_gap(6.0)
        .row_gap(4.0)
        .header(overview_row(review, k))
        .header(order(review, k))
        .footer(
            text("J / K next / previous section · X mark fragment read · A ask · C comment")
                .key("hint")
                .font(k.ty.text_xsmall.lh(19.0))
                .color(k.c.text_muted)
                .wrap()
                .w_full()
                .px(10.0),
        );
    for row in rows {
        list = list.child(row);
    }
    col()
        .key("sections")
        .w(330.0)
        .h_full()
        .min_h(0.0)
        .fill(k.c.layer_01)
        .border_sides([0.0, 1.0, 0.0, 0.0], k.c.border_muted)
        .child(list.build(k))
}

fn overview_row(review: &Review, k: &Kit) -> El {
    let checks = &review.guide.guide.ticket_check;
    let met = checks
        .iter()
        .filter(|c| c.verdict == TicketCheckVerdict::Met)
        .count();
    let detail = if checks.is_empty() {
        "summary".to_owned()
    } else {
        format!("summary · ticket {met}/{} met", checks.len())
    };
    let selected = review.screen == Screen::Overview;
    let row = SidebarRow::new("Overview")
        .detail(detail)
        .height(36.0)
        .selected(selected)
        .on_select(|s: &mut State, _: &mut Tx| s.review_mut().screen = Screen::Overview)
        .build(k)
        .key("nav-overview");
    if selected {
        return row.fill(k.c.layer_03);
    }
    row
}

fn order(review: &Review, k: &Kit) -> El {
    let selected = STRATEGIES
        .iter()
        .position(|&s| review.order == OrderChoice::Strategy(s));
    let toggle = SegmentedControl::new(&["Consumers first", "Definitions first"], selected)
        .label("Reading order")
        .width(None)
        .on_pick(|s: &mut State, i, _: &mut Tx| s.review_mut().set_strategy(STRATEGIES[i]))
        .build(&theme::controls(k))
        .key("order");
    col()
        .w_full()
        .gap(8.0)
        .pt(12.0)
        .px(10.0)
        .child(
            text("READING ORDER")
                .font(k.ty.text_xsmall_medium)
                .color(k.c.text_muted),
        )
        .child(toggle)
}

fn section_row(review: &Review, section: SectionRef, n: usize, k: &Kit) -> El {
    let guide = &review.guide;
    let id = guide.id(section);
    let progress = review.section_progress(section);
    let (read, all) = progress;
    let noun = if all == 1 { "fragment" } else { "fragments" };
    let detail = match section {
        SectionRef::Guide(i) => format!(
            "{} · {read} / {all} {noun}",
            role_name(guide.guide.sections[i].role)
        ),
        SectionRef::Tool(_) => format!("{read} / {all} {noun}"),
    };
    let title = format!("{n} · {}", guide.title(section));
    let selected = review.screen == Screen::Reader && review.reader.at == section;
    let changed = guide
        .guide
        .update
        .as_ref()
        .is_some_and(|u| u.changed_section_ids.iter().any(|c| c == id));
    let changed = (changed && read < all).then(|| pill("Changed", k.c.warning, k).key("changed"));
    let lines = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(3.0)
        .child(
            text(title.clone())
                .font(k.ty.body.lh(19.0))
                .color(if selected {
                    k.c.text_strong
                } else {
                    k.c.text_weak
                })
                .wrap()
                .w_full(),
        )
        .child(
            text(detail.clone())
                .font(k.ty.text_xsmall)
                .color(k.c.text_muted),
        );
    let line = row()
        .key(format!("section-{id}"))
        .w_full()
        .items_start()
        .gap(10.0)
        .px(10.0)
        .py(9.0)
        .radius(8.0)
        .child(ring(section, progress, k).key(format!("section-tick-{id}")))
        .child(lines)
        .children(changed)
        .label(format!("{title}, {detail}"))
        .focus_selected(selected)
        .on_press_tx(move |s: &mut State, tx: &mut Tx| s.review_mut().open(section, tx))
        .role("listitem");
    let line = if selected {
        line.fill(k.c.layer_03)
    } else {
        line
    };
    k.interactive(line)
}

fn role_name(role: SectionRole) -> &'static str {
    match role {
        SectionRole::Context => "Context",
        SectionRole::Core => "Core",
        SectionRole::Supporting => "Supporting",
        SectionRole::Mechanical => "Mechanical",
        SectionRole::Test => "Test",
        SectionRole::Generated => "Generated",
    }
}
