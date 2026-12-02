# Archive and mail

Feature `pdf`.

```rust
let pdf = facturx.pdf(&invoice).await?;
let path = facturx.archive(&pdf).await?;         // factures/2026/F-2026-00042.pdf
facturx.mail(&pdf, "compta@globex.fr").await?;   // the PDF attached, a short message in French
```

## Archive

`archive` files the PDF on the disk named by `FACTURX_DISK` (`local` by default; S3 with Laravel's
`s3` feature), under `FACTURX_DIRECTORY` (`factures`) and the year. It returns the path. It refuses to
replace an invoice already filed (`FX-ARCHIVE-EXISTS`): correct it with a credit note and a new
invoice. A disk that is not configured is `FX-ARCHIVE-DISK`.

## Mail

`mail` goes through the application's mailer, with the PDF attached and a message in French that names
the document, its date and its amount, and the due date, or the date of payment for an invoice
paid in full. Replies go to the seller's e-mail address
(`FACTURX_SELLER_EMAIL`). A failure is `FX-MAIL`.

Both steps run after the transaction that took the number (see `numbering.md`).

## In tests

Fake the disk and the mailer so nothing leaves the machine:

```rust
let disk = laravel::storage::fake("local")?;
let mail = laravel::mail::fake();
```

Runnable: `examples/archive_and_mail.rs`. See `testing.md`.
