//! Gap-free numbers on a database server, where requests run at once: MySQL and PostgreSQL lock
//! rows, and two requests that start a series together must neither deadlock nor share a number.
//!
//! Runs when `FACTURX_TEST_DATABASE_URL` names a server, as the CI does with
//! `--features database,laravel-rust/database-mysql` or `database-postgres`; skipped otherwise.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::Barrier;

use facturx_laravel_rust::{FacturX, FacturXServiceProvider, Kind, Prefixes, Settings};
use laravel::db;
use laravel::testing::prelude::*;

/// How many requests take a number at once.
const REQUESTS: usize = 8;

fn server() -> Option<&'static str> {
    std::env::var("FACTURX_TEST_DATABASE_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
        .map(|url| &*Box::leak(url.into_boxed_str()))
}

fn create() -> Application {
    Application::configure()
        .for_testing("")
        .with_envs([("DATABASE_URL", server().unwrap_or("sqlite::memory:"))])
        .with_providers(|providers| {
            providers.add(FacturXServiceProvider);
        })
        .create()
}

/// A service numbering in a series of its own, so that every run starts a new one.
fn facturx(prefix: &str) -> Arc<FacturX> {
    Arc::new(FacturX::new(
        common::seller(),
        Settings {
            prefixes: Prefixes {
                invoice: prefix.to_owned(),
                ..Prefixes::default()
            },
            ..Settings::default()
        },
    ))
}

/// `REQUESTS` tasks, each taking a number in its own transaction. Every transaction is open before
/// any takes its number, and each stays open a moment as saving an invoice would. Fails unless the
/// transactions overlapped, so that a run where they happened one after another cannot pass for a
/// concurrent one.
async fn take_at_once(facturx: &Arc<FacturX>) -> Vec<String> {
    let date = common::date("2026-12-02");
    let all_open = Arc::new(Barrier::new(REQUESTS));
    let tasks: Vec<_> = (0..REQUESTS)
        .map(|_| {
            let facturx = Arc::clone(facturx);
            let all_open = Arc::clone(&all_open);
            laravel::task::spawn(async move {
                let start = Instant::now();
                let number = db::transaction(async |tx| {
                    // A first query starts the transaction on the server, then all wait together.
                    tx.query("SELECT 1").statement().await?;
                    all_open.wait().await;
                    let number = facturx.next_number(Kind::Invoice, date).await?;
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    Ok(number)
                })
                .await;
                (number, start, Instant::now())
            })
        })
        .collect();
    let mut numbers = Vec::new();
    let mut spans = Vec::new();
    for task in tasks {
        let (number, start, end) = task.await.expect("the task ran");
        numbers.push(number.expect("a number"));
        spans.push((start, end));
    }
    let overlapping = spans
        .iter()
        .enumerate()
        .any(|(i, a)| spans[i + 1..].iter().any(|b| a.0 < b.1 && b.0 < a.1));
    assert!(overlapping, "the transactions ran one after another");
    numbers.sort();
    numbers
}

#[laravel::test(app = create)]
async fn requests_that_take_numbers_at_once_get_every_number_once(app: Application) {
    if server().is_none() {
        // The CI sets FACTURX_REQUIRE_SERVER, so that a missing server fails instead of passing.
        assert!(
            std::env::var_os("FACTURX_REQUIRE_SERVER").is_none(),
            "FACTURX_REQUIRE_SERVER is set but FACTURX_TEST_DATABASE_URL names no server"
        );
        eprintln!("skipped: FACTURX_TEST_DATABASE_URL names no database server");
        return;
    }
    app.command("migrate").await.assert_successful();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("a clock after 1970")
        .as_millis();
    let prefix = format!("T{stamp}");
    let facturx = facturx(&prefix);

    let (first, second) = app
        .scope(async || (take_at_once(&facturx).await, take_at_once(&facturx).await))
        .await;

    let expected = |from: usize| -> Vec<String> {
        (from..from + REQUESTS)
            .map(|n| format!("{prefix}-2026-{n:05}"))
            .collect()
    };
    assert_eq!(
        first,
        expected(1),
        "a new series, started by every request at once"
    );
    assert_eq!(second, expected(1 + REQUESTS), "an existing series");
}
