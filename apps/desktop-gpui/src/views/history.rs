//! The History page: one row per finished, failed or cancelled run, newest first. The runs
//! are kept across launches (see `history_store`), so the list survives a restart.

use gpui_kit::component::table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::present::history_row;
use crate::store::{SessionStore, StoreEvent};
use crate::views::{card, empty_state, muted};

pub struct HistoryView {
    store: Entity<SessionStore>,
    _subscription: Subscription,
}

impl HistoryView {
    pub fn new(store: Entity<SessionStore>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.subscribe(&store, |_, _, _: &StoreEvent, cx| cx.notify());
        Self {
            store,
            _subscription: subscription,
        }
    }
}

/// A coloured status pill for an outcome: green for a finished test, amber for a cancelled
/// one, red for a failure.
fn outcome_tag(outcome: &str) -> AnyElement {
    let tag = if outcome == "Finished" {
        Tag::success()
    } else if outcome.starts_with("Failed") {
        Tag::danger()
    } else {
        Tag::warning()
    };
    tag.rounded_full()
        .child(outcome.to_string())
        .into_any_element()
}

impl Render for HistoryView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<_> = self
            .store
            .read(cx)
            .history()
            .iter()
            .map(history_row)
            .collect();
        let count = rows.len();
        let body: AnyElement = if rows.is_empty() {
            empty_state(
                "No tests yet",
                "Finished, failed and cancelled tests are listed here and kept after you quit.",
                cx,
            )
            .into_any_element()
        } else {
            let head = TableHeader::new().child(
                TableRow::new()
                    .child(TableHead::new().child("Time"))
                    .child(TableHead::new().child("Transport"))
                    .child(TableHead::new().child("Target"))
                    .child(TableHead::new().child("Direction"))
                    .child(TableHead::new().text_right().child("Rate"))
                    .child(TableHead::new().child("Outcome")),
            );
            let body = rows.into_iter().fold(TableBody::new(), |body, row| {
                body.child(
                    TableRow::new()
                        .child(TableCell::new().child(muted(row.time, cx)))
                        .child(TableCell::new().child(row.transport))
                        .child(TableCell::new().child(row.target))
                        .child(TableCell::new().child(row.direction))
                        .child(TableCell::new().text_right().child(row.rate))
                        .child(TableCell::new().child(outcome_tag(&row.outcome))),
                )
            });
            Table::new().child(head).child(body).into_any_element()
        };
        let summary = h_flex().child(muted(format!("{count} saved"), cx));
        v_flex()
            .gap_3()
            .child(summary)
            .child(card("All tests", body, cx))
    }
}
