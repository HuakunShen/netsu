//! The History page: one row per finished, failed or cancelled run, newest first.

use gpui_kit::component::table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow};
use gpui_kit::component::{v_flex, ActiveTheme as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::present::history_row;
use crate::store::{SessionStore, StoreEvent};
use crate::views::{card, empty_state};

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

impl Render for HistoryView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<_> = self
            .store
            .read(cx)
            .snapshot
            .history
            .iter()
            .map(history_row)
            .collect();
        let danger = cx.theme().colors.danger;
        let body: AnyElement = if rows.is_empty() {
            empty_state(
                "No tests yet",
                "Finished, failed and cancelled tests are listed here.",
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
                let failed = row.outcome.starts_with("Failed");
                let outcome = div()
                    .when(failed, |d| d.text_color(danger))
                    .child(row.outcome);
                body.child(
                    TableRow::new()
                        .child(TableCell::new().child(row.time))
                        .child(TableCell::new().child(row.transport))
                        .child(TableCell::new().child(row.target))
                        .child(TableCell::new().child(row.direction))
                        .child(TableCell::new().text_right().child(row.rate))
                        .child(TableCell::new().child(outcome)),
                )
            });
            Table::new().child(head).child(body).into_any_element()
        };
        v_flex().child(card("All tests", body, cx))
    }
}
