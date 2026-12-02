//! `next_number` must stay usable from handlers, commands and queued jobs, which need a `Send` future.
#![cfg(feature = "database")]

use facturx_laravel_rust::{Date, FacturX, Kind};

fn assert_send<T: Send>(_: &T) {}

#[allow(dead_code, clippy::unused_async, reason = "compile-time check only")]
async fn probe(facturx: &FacturX) {
    let future = facturx.next_number(Kind::Invoice, Date::new(2026, 1, 1).expect("a valid date"));
    assert_send(&future);
}

#[test]
fn next_number_future_is_send() {}
