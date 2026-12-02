# Numbering without gaps

Needs the `database` feature and a database backend chosen by the application (see `setup.md`).
The provider registers a migration for the `facturx_sequences` table; run `laravel migrate`.

`facturx.next_number(kind, date).await?` hands out `F-2026-00042`: prefix, year, five digits, one
series per prefix and per year (`Invoice`, `CreditNote` and `DepositCreditNote`, `Deposit`). The
series' row is locked while the number is taken, so call it in the transaction that saves the
invoice: a rollback gives the number back.

```rust
let invoice = db::transaction(async |_| {
    let number = facturx.next_number(Kind::Invoice, date).await?; // F-2026-00001, then 00002...
    let invoice = Invoice::new(number, date, customer).nature(Nature::Services).line(line);
    facturx.prepare(&invoice)?; // a refused invoice rolls back and gives its number back
    db::table("invoices").insert(values! { number: invoice.number.clone(), order_id: order_id }).await?;
    Ok(invoice)
})
.await?;
```

The returned future is `Send`: it works in a handler, a `#[command]` or a scheduled task.

## Order of operations

1. In one transaction: take the number, build the invoice, check it with `facturx.prepare(&invoice)?`,
   and save its row. An invoice the rules refuse then rolls the transaction back, and the number with
   it: checking it after the commit would leave a hole in the sequence.
2. After it commits: render (`pdf`), archive, mail.
3. If a later step fails, render again from what the row stored (number, date, lines) and never take
   another number: the number is spent, and `archive` refuses to replace an invoice already filed.

Keep the sequence sound:

- Take the number on the application's default database connection, inside the transaction that
  saves the invoice. A transaction on another connection would commit the number on its own.
- Put a unique index on the invoice number column of your own table. A number typed by hand
  (`Invoice::new("F-2026-00042", ..)`, as in the examples) is not taken from the series, and the
  series would hand it out again later: in production, take every number from `next_number`.
- Numbers follow each other in the order they are taken. Take them in the order of the invoice dates
  (do not number an invoice dated earlier after one dated later): the law wants an unbroken
  chronological sequence.

Each number is taken by one `INSERT … ON CONFLICT DO UPDATE` (`ON DUPLICATE KEY UPDATE` on MySQL
and MariaDB), which needs MySQL 8.0.19 or later. A MariaDB server, as in XAMPP, must be declared as
such: `DATABASE_URL=mariadb://…`, not `mysql://…`, or it is sent MySQL 8 syntax it refuses
(`FX-NUMBERING` then says so). Requests that take numbers at once are tested on MariaDB, MySQL and
PostgreSQL: they queue on the series' row and never share a number.

If the table is missing the error is `FX-NUMBERING`: run `laravel migrate`. A prefix the French
rules would refuse is refused before any number is spent (`FX-PREFIX`).

On a fake service the numbers are counted in memory (see `testing.md`). To test the real numbering,
use an in-memory SQLite database migrated with `app.command("migrate")`; `testing.md` has the recipe.

Runnable: `examples/numbering.rs` (`cargo run --example numbering --features database`) takes
`F-2026-00001` and `F-2026-00002` on an in-memory SQLite database.
