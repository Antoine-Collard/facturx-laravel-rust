//! Gap-free invoice numbers, on an in-memory SQLite database.

mod common;

use facturx_laravel_rust::{FacturX, FacturXServiceProvider, Kind};
use laravel::db::{self, values};
use laravel::testing::prelude::*;

/// An in-memory database migrated with the `migrate` command. `refresh_database()` is avoided: on
/// Windows it hands sqlx-sqlite 0.9.1 a file path it cannot turn back into a URL.
fn configure(envs: &[(&'static str, &'static str)]) -> Application {
    Application::configure()
        .for_testing("")
        .with_envs([("DATABASE_URL", "sqlite::memory:")])
        .with_envs(envs.iter().copied())
        .with_providers(|providers| {
            providers.add(FacturXServiceProvider);
        })
        .create()
}

fn create() -> Application {
    configure(&[])
}

fn create_with_prefixes() -> Application {
    configure(&[
        ("FACTURX_PREFIX", "FAC"),
        ("FACTURX_CREDIT_NOTE_PREFIX", "AV"),
        ("FACTURX_DEPOSIT_PREFIX", "AC"),
    ])
}

#[laravel::test(app = create_with_prefixes)]
async fn the_configured_prefixes_name_the_series(app: Application) {
    app.command("migrate").await.assert_successful();
    let facturx = app.resolve::<FacturX>().await;
    let date = common::date("2026-12-02");

    let numbers = app
        .scope(async || {
            vec![
                facturx.next_number(Kind::Invoice, date).await.unwrap(),
                facturx.next_number(Kind::CreditNote, date).await.unwrap(),
                facturx.next_number(Kind::Deposit, date).await.unwrap(),
            ]
        })
        .await;

    assert_eq!(
        numbers,
        ["FAC-2026-00001", "AV-2026-00001", "AC-2026-00001"]
    );
}

#[laravel::test(app = create)]
async fn a_series_goes_past_five_digits_without_truncating(app: Application) {
    app.command("migrate").await.assert_successful();
    let facturx = app.resolve::<FacturX>().await;
    let date = common::date("2026-12-02");

    let numbers = app
        .scope(async || {
            db::table("facturx_sequences")
                .insert(values! { series: "F-2026".to_owned(), last_number: 99_999_i64 })
                .await
                .unwrap();
            vec![
                facturx.next_number(Kind::Invoice, date).await.unwrap(),
                facturx.next_number(Kind::Invoice, date).await.unwrap(),
            ]
        })
        .await;

    assert_eq!(numbers, ["F-2026-100000", "F-2026-100001"]);
}

#[laravel::test(app = create)]
async fn numbers_follow_each_other_in_one_series_per_kind_and_year(app: Application) {
    app.command("migrate").await.assert_successful();
    let facturx = app.resolve::<FacturX>().await;
    let december = common::date("2026-12-02");

    let numbers = app
        .scope(async || {
            vec![
                facturx.next_number(Kind::Invoice, december).await.unwrap(),
                facturx.next_number(Kind::Invoice, december).await.unwrap(),
                facturx
                    .next_number(Kind::CreditNote, december)
                    .await
                    .unwrap(),
                facturx.next_number(Kind::Deposit, december).await.unwrap(),
                facturx
                    .next_number(Kind::Invoice, common::date("2027-01-04"))
                    .await
                    .unwrap(),
                facturx.next_number(Kind::Invoice, december).await.unwrap(),
            ]
        })
        .await;

    assert_eq!(
        numbers,
        [
            "F-2026-00001",
            "F-2026-00002",
            "A-2026-00001",
            "FA-2026-00001",
            "F-2027-00001",
            "F-2026-00003",
        ]
    );
}

#[laravel::test(app = create)]
async fn a_rolled_back_invoice_gives_its_number_back(app: Application) {
    app.command("migrate").await.assert_successful();
    let facturx = app.resolve::<FacturX>().await;
    let date = common::date("2026-12-02");

    let next = app
        .scope(async || {
            facturx.next_number(Kind::Invoice, date).await.unwrap();
            let failed: laravel::Result<String> = db::transaction(async |_| {
                facturx.next_number(Kind::Invoice, date).await?;
                Err(laravel::abort_with(500, "the invoice could not be saved"))
            })
            .await;
            assert!(failed.is_err());
            facturx.next_number(Kind::Invoice, date).await.unwrap()
        })
        .await;

    assert_eq!(next, "F-2026-00002", "no hole after a rollback");
}
