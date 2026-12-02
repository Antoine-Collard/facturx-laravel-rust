# Numbering without gaps

Needs the `database` feature and a database backend chosen by the application (see `setup.md`).
The provider registers a migration for the `facturx_sequences` table; run `laravel migrate`.

`facturx.next_number(kind, date).await?` hands out `F-2026-00042`: prefix, year, five digits, one
series per `Kind` (`Invoice`, `CreditNote`, `Deposit`) and per year. The row is locked while the number
is taken, so call it in the transaction that saves the invoice: a rollback gives the number back.

```rust
let number = db::transaction(async |_| {
    let number = facturx.next_number(Kind::Invoice, date).await?; // F-2026-00001, then 00002...
    db::table("invoices").insert(values! { number: number.clone(), order_id: order_id }).await?;
    Ok(number)
})
.await?;
```

The returned future is `Send`: it works in a handler, a `#[command]` or a scheduled task.

## Order of operations

1. Take the number and save the invoice row in one transaction.
2. After it commits: render (`pdf`), archive, mail.
3. If a later step fails, render again with the number stored in the row and never take another: the
   number is spent, and `archive` refuses to replace an invoice already filed.

If the table is missing the error is `FX-NUMBERING`: run `laravel migrate`.

On a fake service the numbers are counted in memory (see `testing.md`). To test the real numbering,
use an in-memory SQLite database migrated with `app.command("migrate")`; `testing.md` has the recipe.

Runnable: `examples/numbering.rs` (`cargo run --example numbering --features database`) takes
`F-2026-00001` and `F-2026-00002` on an in-memory SQLite database.
