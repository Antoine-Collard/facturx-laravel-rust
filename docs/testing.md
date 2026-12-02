# Testing your application

```rust
let facturx = app.swap(FacturX::fake());

app.post("/orders/7/invoice").await.assert_ok();

facturx.assert_issued(|invoice| invoice.customer.name == "Globex SAS");
```

## The fake

`FacturX::fake()` checks every invoice exactly as the real service does, French rules and EN 16931
included. `pdf`, `xml` and `embed` then record the invoice instead of rendering it (`pdf` returns an
empty PDF); `prepare` alone does not record.

- Its sample seller is `Entreprise de test SAS`, SIREN 111111118. `FacturX::new(seller, settings).with_fake()`
  keeps your own.
- Read what was issued with `issued()`, in order, or `assert_issued(|invoice| ..)`,
  `assert_issued_count(n)` and `assert_nothing_issued()`. They panic on a service that is not a fake.
- `next_number` on a fake counts in memory, per prefix and per year (`F-2026-00001`, `F-2026-00002`,
  `A-2026-00001`), so route tests need no migration.

## Archive and mail

`archive` and `mail` on a fake still reach the disk and the mailer, so fake those too:

```rust
let disk = laravel::storage::fake("local")?;
let mail = laravel::mail::fake();
// ... the request that issues, archives and mails the invoice
mail.assert_sent_times::<laravel::mail::Message>(1);
mail.assert_sent_where::<laravel::mail::Message>(|sent| sent.has_to("compta@globex.fr"));
let bytes = disk.get("factures/2026/F-2026-00042.pdf").await?;
assert!(FacturX::inspect(&bytes).is_acceptable());
```

A `TestResponse` has no bytes accessor: read the archived PDF back from the faked disk, as above.

## Real numbering, on any platform

To test `next_number` against a database, use an in-memory SQLite database, an empty base path, and
migrate with the `migrate` command at the start of the test (not `refresh_database()`):

```rust
fn create() -> Application {
    Application::configure()
        .for_testing("")
        .with_envs([("DATABASE_URL", "sqlite::memory:")]) // FACTURX_* variables go through with_envs too
        .with_providers(|providers| {
            providers.add(FacturXServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn numbers_follow_each_other(app: Application) {
    app.command("migrate").await.assert_successful();
    let facturx = app.resolve::<FacturX>().await;
    let number = app
        .scope(async || facturx.next_number(Kind::Invoice, date).await.unwrap())
        .await;
    assert_eq!(number, "F-2026-00001");
}
```

The package's own `examples/numbering.rs` uses this setup. The `database`
feature and a SQLite backend (`database-sqlite`) must be enabled.

## A route test, end to end

A route that numbers an invoice in the database and answers with its PDF, tested with the real
service: migrate first, pin the clock so the number and the date are known, then check the headers
and the row the route wrote.

```rust
use laravel::testing::{InteractsWithDatabase, MakesHttpRequests};
use serde_json::json;

#[laravel::test(app = create)] // create() as above, with the FACTURX_SELLER_* variables in with_envs
async fn the_invoice_route_answers_a_numbered_pdf(app: Application) {
    app.command("migrate").await.assert_successful();
    app.travel_to("2026-12-02T10:00:00Z".parse::<laravel::time::Timestamp>().unwrap());

    let response = app.post("/orders/7/invoice").await;

    response
        .assert_ok()
        .assert_header("content-type", "application/pdf")
        .assert_header("content-disposition", "inline; filename=\"F-2026-00001.pdf\"");
    assert!(response.text().starts_with("%PDF-"));
    app.assert_database_has("facturx_sequences", json!({ "series": "F-2026" })).await;
}
```

- `facturx_laravel_rust::today()` follows `travel_to`, in the Europe/Paris time zone.
- `refresh_database()` and a `DB_CONNECTION` variable do not set up SQLite in memory: use
  `DATABASE_URL=sqlite::memory:` and the `migrate` command, as above.
- A failed header assertion prints the whole body: for a PDF, pages of binary text. A refused
  invoice answers 422 with the `[FX-…]` message instead, which is where to look first.

## Other notes

- `app.travel_to(..)` moves the clock, and `facturx_laravel_rust::today()` follows it (the date in
  Paris).
- `app.command` mangles Windows backslashes in a path: use `app.command_args(["facturx:check", path])`.
- The crate re-exports `en16931`, `en16931_formats`, `Date` and `Decimal`.
- `dec!` needs the `macros` feature of `rust_decimal`.

Runnable: `examples/fake.rs`.
