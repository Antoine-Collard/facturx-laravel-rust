# facturx-laravel-rust

[![CI](https://github.com/Antoine-Collard/facturx-laravel-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/Antoine-Collard/facturx-laravel-rust/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/facturx-laravel-rust.svg)](https://crates.io/crates/facturx-laravel-rust)
[![docs.rs](https://img.shields.io/docsrs/facturx-laravel-rust)](https://docs.rs/facturx-laravel-rust)
[![MIT](https://img.shields.io/crates/l/facturx-laravel-rust.svg)](LICENSE.md)

French e-invoicing (facture électronique) for Laravel Rust: it issues Factur-X (ZUGFeRD-compatible) PDF/A-3 e-invoices for
France that carry the EN 16931 XML (profile EN 16931 only), after checking them against EN 16931 and the French rules.
It also handles credit notes (avoirs), deposit invoices (acomptes), discounts, gap-free numbering,
archive and mail of the PDF, and validation of received e-invoices, against the official French
schematron with the feature `official-rules`. It produces and checks invoices; it does not transmit
them to a plateforme agréée.

Use it in a [Laravel Rust](https://laravel.com/rust) (`laravel-rust`) application that issues invoices to French
customers. To parse, convert or validate UBL, CII or ZUGFeRD files without a framework or a PDF, use
[`en16931-formats`](https://crates.io/crates/en16931-formats) directly: this crate builds on it, and on
[`en16931`](https://crates.io/crates/en16931) and [`typst-laravel`](https://crates.io/crates/typst-laravel).

The API is in English; everything a customer or an accountant reads (mentions, error messages, the
mail) is in French.

## Install

```shell
cargo add facturx-laravel-rust             # features: `pdf` (default), `database`, `official-rules`
cargo add rust_decimal --features macros   # the dec! macro of the examples
```

Register the provider in `src/app.rs`:

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(facturx_laravel_rust::FacturXServiceProvider);
    })
```

Describe the seller in `.env` (every variable and its default: [docs/setup.md](docs/setup.md)):

```dotenv
FACTURX_SELLER_NAME="Atelier Exemple SAS"
FACTURX_SELLER_SIREN=111111118
FACTURX_SELLER_VAT_NUMBER=FR44111111118
FACTURX_SELLER_STREET="12 rue des Lilas"
FACTURX_SELLER_POST_CODE=69003
FACTURX_SELLER_CITY="Lyon"
FACTURX_IBAN=FR7630006000011234567890189
```

## Issue an invoice

```rust
use laravel::container::Inject;
use facturx_laravel_rust::{Address, Customer, Date, FacturX, Invoice, InvoicePdf, Line, Nature};
use rust_decimal::dec;

pub async fn show(facturx: Inject<FacturX>) -> laravel::Result<InvoicePdf> {
    let customer = Customer::business(
        "Globex SAS",
        "222222226",
        Address::new("5 avenue des Tilleuls", "75011", "Paris"),
    );
    let invoice = Invoice::new("F-2026-00042", Date::new(2026, 12, 2)?, customer)
        .nature(Nature::Services) // mandatory: Goods, Services or Mixed
        .line(Line::new("Accompagnement stratégique", dec!(3), dec!(450), dec!(20)).unit("DAY"))
        .line(Line::new("Synthèse écrite", dec!(1), dec!(300), dec!(20)));

    facturx.pdf(&invoice).await
}
```

What you get from that one call:

- **French mentions, written for you.** Nature of the operations, early-payment discount, late
  penalties, the 40 € recovery indemnity for business customers, the art. 293 B franchise mention,
  reverse charge, VAT on debits (also carried in the XML, BT-8).
- **Identifiers checked before anything is issued.** SIREN, SIRET and French VAT numbers.
- **EN 16931 validation.** An invoice that would be rejected is never produced.
- **One source of truth.** Totals and VAT are computed once, per rate, in fixed-point decimals; the PDF
  prints the same numbers the XML carries.
- **A clean template, zero setup.** The bundled Typst template renders in-process, without Chrome.
- **Received invoices checked too.** Factur-X, ZUGFeRD, CII or UBL, with French rules on top, and
  with feature `official-rules` the official BR-FR schematron of the French flow, in pure Rust.

## Tasks

Each task has a page in `docs/` (index: [docs/llms.txt](docs/llms.txt)) and a compiled program in
`examples/`.

**Build, read totals, answer from a handler** ([docs/issue.md](docs/issue.md)): a refused invoice
answers 422 with `?`; `Invoice` deserializes from JSON.

```rust
let prepared = facturx.prepare(&invoice)?;     // every check, once
let xml = facturx.xml(&invoice)?;              // the CII XML alone
let due = prepared.invoice().totals.due.into_decimal();
```

**Credit note and deposit** ([docs/credit-notes-and-deposits.md](docs/credit-notes-and-deposits.md)):

```rust
let credit_note = Invoice::credit_note("A-2026-00001", date, customer.clone(), "F-2026-00042", issue_date)
    .nature(Nature::Services)
    .line(Line::new("Remise commerciale", dec!(1), dec!(100), dec!(20)));
let deposit = Invoice::deposit("FA-2026-00001", deposit_date, customer)
    .nature(Nature::Services)
    .line(Line::new("Acompte de 30 %", dec!(1), dec!(500), dec!(20)));
// the final invoice takes it back before VAT, per rate: .deducts_deposit("FA-2026-00001", deposit_date, dec!(500), dec!(20))
// never .paid(..) for a deposit: the final invoice would declare the deposit's VAT a second time
```

**Discounts** ([docs/discounts.md](docs/discounts.md)):

```rust
Line::new("Conseil", dec!(3), dec!(450), dec!(20)).discount(Discount::percent(dec!(10)).reason("Remise fidélité"))
invoice.discount(Discount::percent(dec!(5)).reason("Remise partenaire")) // whole invoice, per VAT rate
```

**VAT cases** ([docs/vat-regimes.md](docs/vat-regimes.md)): franchise (art. 293 B), reverse charge,
intra-community, export, foreign customers.

```rust
invoice.exemption(Exemption::reverse_charge());    // a 0 % line outside the franchise needs a reason
invoice.exemption(Exemption::eu_reverse_charge()); // a service to a business elsewhere in the EU
invoice.exemption(Exemption::intra_community());   // .delivered_to(address).delivered_on(date)
// franchise: FACTURX_VAT_FRANCHISE=true, every line at 0 %
```

**Gap-free numbers** ([docs/numbering.md](docs/numbering.md)), feature `database`: take the number in
the transaction that saves the invoice.

```rust
let invoice = db::transaction(async |_| {
    let number = facturx.next_number(Kind::Invoice, date).await?; // F-2026-00001, then 00002...
    let invoice = Invoice::new(number, date, customer).nature(Nature::Services).line(line);
    facturx.prepare(&invoice)?; // refused: rolled back, the number is given back
    db::table("invoices").insert(values! { number: invoice.number.clone(), order_id: order_id }).await?;
    Ok(invoice)
})
.await?;
```

**Archive and mail** ([docs/archive-and-mail.md](docs/archive-and-mail.md)):

```rust
let path = facturx.archive(&pdf).await?;         // factures/2026/F-2026-00042.pdf, refused if already there
facturx.mail(&pdf, "compta@globex.fr").await?;   // the PDF attached, in French
```

**Validate a received invoice** ([docs/receive.md](docs/receive.md)): Factur-X, ZUGFeRD, CII or UBL;
or `laravel facturx:check storage/inbox/facture.pdf`.

```rust
let inspection = FacturX::inspect(&bytes);
println!("{inspection}"); // the EN 16931 report, then the French findings with their codes
let acceptable = inspection.is_acceptable();

// feature `official-rules`, after `laravel facturx:rules`: the FNFE-MPE schematron FR CTC too
let inspection = OfficialRules::load()?.inspect(&bytes);
```

**Change the layout** ([docs/issue.md](docs/issue.md)): `laravel facturx:template` copies the Typst
template to `resources/pdf/facturx/invoice.typ`, and from then on that copy is rendered.

**Fix an error** ([docs/errors.md](docs/errors.md)): every message starts with a stable code
(`[FX-NO-LINES]`, `[FR-BUYER-SIREN]`, `Error::code()`) and a French finding ends with an `À faire :`
line, so that a person or an agent can correct the invoice and retry.

## What is checked

French rules, on top of the EN 16931 rules of `en16931`. An invoice you issue is held to all of
them; a received invoice to all but `FR-CREDIT-NOTE`, when its seller or buyer is French:

- `FR-SELLER-SIREN`: present (BT-30, scheme `0002`) and a valid check digit
- `FR-SELLER-SIRET`: valid (BT-29, scheme `0009`) and of that SIREN
- `FR-SELLER-VAT`: present on an invoice that charges VAT, with the right key and SIREN
- `FR-BUYER-SIREN`: a French business customer has a valid one
- `FR-BUYER-VAT`: the customer's French VAT number has the right key and SIREN
- `FR-DUE-DATE`: an invoice with an amount due states its due date or payment terms (it can only
  fire on received invoices: an invoice you issue always gets one)
- `FR-FRANCHISE`: an invoice under the franchise charges no VAT
- `FR-CREDIT-NOTE`: a credit note cites the invoice it corrects and its date
- `FR-CURRENCY`: invoices are in euros
- `FR-NUMBER`, `FR-VAT-RATE`, `FR-DECIMALS`, `FR-DATE`, `FR-SELLER-ADDRESS`, `FR-BUYER-ADDRESS`:
  the invoice number format, the VAT rates, the decimals of quantities and prices, the years, and
  the electronic addresses (scheme 0225, from the SIREN) of the French B2B flow

These are this crate's own checks, not the full "BR-FR" schematron of the French flow (published by
the FNFE-MPE with the XP Z12-012 standard). What you issue is also validated against that schematron
in CI (below). `FacturX::inspect` checks a received invoice with the `FR-*` rules only; with the
feature `official-rules`, `OfficialRules::inspect` runs the schematron FR CTC 1.4.0.04 on it too
([docs/receive.md](docs/receive.md)).

## Standards and scope

- EN 16931-1:2017+A1:2019, embedded as Factur-X profile EN 16931 (`factur-x.xml`,
  `/AFRelationship /Alternative`, Factur-X XMP) in a PDF/A-3b.
- Issued invoices carry what the French B2B flow requires (FNFE-MPE schematron "BR-FR Flux 2", XP
  Z12-012): electronic addresses BT-34 and BT-49 (scheme 0225), the treatment note `BAR` (`B2B`,
  `B2BINT`, `B2C`), the billing framework BT-23 (`B1`/`S1`/`M1`, `B2`/`S2`/`M2` already paid,
  `B4`/`S4`/`M4` after a deposit), and the mentions `AAB`, `PMD` and `PMT` as EN 16931 notes
  (BT-22).
- Validated in CI, one PDF per case, with no finding at all: by
  [Mustang](https://github.com/ZUGFeRD/mustangproject) 2.26.0 (veraPDF, the Factur-X 1.09.2
  schematron and BR-FR Flux 2 v1.3.0), and by
  [einvoice-validator](https://crates.io/crates/einvoice-validator) 0.4.0 against the version in
  force since October 2026, the FNFE-MPE schematron FR CTC 1.4.0.04 (rule sets
  `fr-ctc-factur-x-en16931` and `fr-ctc-cii-en16931`).
- Out of scope: transmission through a *plateforme agréée*, and the MINIMUM, BASIC and EXTENDED
  profiles.

## Agents

The package ships its docs for coding agents:

```shell
laravel facturx:skill   # installs the skill into .agents/skills/factur-x-invoicing
laravel facturx:docs    # prints where the docs of this version are, and their index
```

## Testing

```rust
let facturx = app.swap(FacturX::fake());
app.post("/orders/7/invoice").await.assert_ok();
facturx.assert_issued(|invoice| invoice.customer.name == "Globex SAS");
```

A fake runs every check, records the invoice instead of rendering it, and numbers in memory. Faking the
disk and the mailer, testing real numbering on in-memory SQLite, and the notes on `TestResponse`:
[docs/testing.md](docs/testing.md).

```shell
cargo test --all-features
cargo run --example demo --all-features   # writes a sample PDF and PNG to target/demo
```

## License

MIT
