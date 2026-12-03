use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{
    Button, Kit, Placement, Popover, SegmentedControl, Select, SelectAppearance, Sidebar,
    SidebarRow,
};

use crate::components::{pill, ring};
use crate::guide::SectionRef;
use crate::orders::{OrderChoice, OrderJob, name};
use crate::schema::{ConfigReadingOrdersItem, SectionRole, Strategy, TicketCheckVerdict};
use crate::state::{Review, Screen, State};
use crate::theme;
use crate::view::header::WAITS;

const STRATEGIES: [Strategy; 2] = [Strategy::ConsumersFirst, Strategy::DefinitionsFirst];
/// The trigger's width: the sidebar's, less its inset, the control's padding and the menu's own.
const MENU_W: f32 = 330.0 - 2.0 * 12.0 - 2.0 * 10.0 - 2.0 * 4.0;

pub fn sidebar(s: &State, review: &Review, k: &Kit, layer: &mut Vec<El>) -> El {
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
        .header(order(s, review, k, layer))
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

fn order(s: &State, review: &Review, k: &Kit, layer: &mut Vec<El>) -> El {
    let configured = s
        .home
        .config
        .as_ref()
        .map_or(&[][..], |r| r.config.reading_orders.as_slice());
    let control = if configured.is_empty() {
        toggle(review, k)
    } else {
        picker(s, review, configured, k, layer)
    };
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
        .child(control)
        .children(status(s, review, configured, k))
}

fn toggle(review: &Review, k: &Kit) -> El {
    let selected = STRATEGIES
        .iter()
        .position(|&s| review.order == OrderChoice::Strategy(s));
    SegmentedControl::new(&["Consumers first", "Definitions first"], selected)
        .label("Reading order")
        .width(None)
        .on_pick(|s: &mut State, i, _: &mut Tx| s.pick_order(OrderChoice::Strategy(STRATEGIES[i])))
        .build(&theme::controls(k))
        .key("order")
}

/// The custom entries need the guide's session, as a question does, even for an order the guide has.
fn picker(
    s: &State,
    review: &Review,
    configured: &[ConfigReadingOrdersItem],
    k: &Kit,
    layer: &mut Vec<El>,
) -> El {
    let working = match s.orders.get(&review.guide_dir) {
        Some((id, OrderJob::Running(_) | OrderJob::Waiting)) => Some(id.to_owned()),
        _ => None,
    };
    let shown = working.map_or_else(|| review.order.clone(), OrderChoice::Custom);
    let current = name(&shown, configured);
    let field = Select::new("order-select", &[current.as_str()])
        .label("Reading order")
        .appearance(SelectAppearance::Field)
        .fill()
        .current(Some(current.as_str()))
        .open(review.order_open)
        .on_toggle(|s: &mut State| {
            let review = s.review_mut();
            review.order_open = !review.order_open;
        })
        .trigger(&theme::controls(k));
    let unavailable = unavailable(s, review);
    let mut list = col()
        .key("order-options")
        .role("listbox")
        .label("Reading order")
        .focus_group()
        .w(MENU_W)
        .gap(2.0);
    for strategy in STRATEGIES {
        let choice = OrderChoice::Strategy(strategy);
        let key = format!("order-{strategy}");
        list = list.child(option(&choice, &shown, configured, key, None, k));
    }
    list = list.child(
        el().w(MENU_W - 12.0)
            .h(1.0)
            .mx(6.0)
            .my(4.0)
            .fill(k.c.border_muted),
    );
    for order in configured {
        let choice = OrderChoice::Custom(order.id.to_string());
        let key = format!("order-custom-{}", order.id.as_str());
        list = list.child(option(&choice, &shown, configured, key, unavailable, k));
    }
    let menu = Popover::new("order-menu")
        .trigger(field)
        .label("Reading order")
        .padding(4.0)
        .placement(Placement::BottomStart)
        .open(review.order_open)
        .on_close(|s: &mut State| s.review_mut().order_open = false)
        .child(list)
        .build(k, layer);
    col().key("order").w_full().child(menu)
}

fn option(
    choice: &OrderChoice,
    shown: &OrderChoice,
    configured: &[ConfigReadingOrdersItem],
    key: String,
    unavailable: Option<&'static str>,
    k: &Kit,
) -> El {
    let label = name(choice, configured);
    let selected = choice == shown;
    let check = icon(k.glyph.check_small, 14.0)
        .color(k.c.info.fg)
        .opacity(if selected { 1.0 } else { 0.0 });
    let line = row()
        .key(key)
        .role("option")
        .label(label.clone())
        .checked(selected)
        .w_full()
        .h(30.0)
        .pl(8.0)
        .pr(10.0)
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .child(el().size(14.0, 14.0).center().child(check).a11y_hidden())
        .child(
            text(label)
                .font(k.ty.text_small)
                .color(k.c.text_base)
                .truncate()
                .a11y_hidden(),
        );
    if let Some(why) = unavailable {
        return line.disabled(true).opacity(0.45).help(why);
    }
    let choice = choice.clone();
    let line = line
        .focusable(true)
        .focus_selected(selected)
        .focus_highlight(k.c.hover)
        .on_press(move |s: &mut State| {
            s.review_mut().order_open = false;
            s.pick_order(choice.clone());
        });
    k.interactive(line)
}

/// Why a custom order cannot be worked out now; the reasons `State::can_send` folds into one.
fn unavailable(s: &State, review: &Review) -> Option<&'static str> {
    if s.can_send() {
        None
    } else if !review.has_session() {
        Some("This guide has no session to work out an order")
    } else if s.is_updating() || review.updated.is_some() {
        Some(WAITS)
    } else {
        Some("Only the latest guide can work out an order")
    }
}

fn status(
    s: &State,
    review: &Review,
    configured: &[ConfigReadingOrdersItem],
    k: &Kit,
) -> Option<El> {
    let custom = |id: &str| name(&OrderChoice::Custom(id.to_owned()), configured);
    let again = |label: &str| {
        let button = Button::new(label).on_press(|s: &mut State| s.order_again());
        let button = match unavailable(s, review) {
            Some(why) => button.disabled(true).help(why),
            None => button,
        };
        button.build(k).key("order-again")
    };
    let (key, words, ink, button) = match s.orders.get(&review.guide_dir) {
        Some((id, OrderJob::Running(_) | OrderJob::Waiting)) => {
            let cancel = Button::new("Cancel")
                .on_press(|s: &mut State| s.cancel_order())
                .build(k)
                .key("order-cancel");
            let words = format!("Working out {}…", custom(id));
            ("order-working", words, k.c.text_muted, cancel)
        }
        Some((id, OrderJob::Failed(why))) => {
            let words = format!("Couldn't work out {}: {why}", custom(id));
            ("order-error", words, k.c.danger.fg, again("Try again"))
        }
        None => {
            let words = out_of_date(review, configured)?.to_owned();
            (
                "order-old",
                words,
                k.c.text_muted,
                again("Work it out again"),
            )
        }
    };
    let line = row()
        .w_full()
        .items_start()
        .gap(10.0)
        .pt(2.0)
        .child(
            text(words)
                .key(key)
                .font(k.ty.text_xsmall.lh(18.0))
                .color(ink)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(button);
    Some(line)
}

fn out_of_date(review: &Review, configured: &[ConfigReadingOrdersItem]) -> Option<&'static str> {
    let OrderChoice::Custom(id) = &review.order else {
        return None;
    };
    let guide = &review.guide.guide;
    let stored = guide.custom_orders.iter().find(|o| &o.id == id)?;
    let prompt = configured
        .iter()
        .find(|o| o.id.as_str() == id)
        .map(|o| o.prompt.as_str());
    if stored.head_sha.as_str() != guide.change_head.as_str() {
        Some("Worked out before the guide was updated.")
    } else if prompt != Some(stored.prompt.as_str()) {
        Some("Worked out from an earlier prompt.")
    } else {
        None
    }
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
