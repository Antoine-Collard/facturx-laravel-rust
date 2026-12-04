<div align="center">

# facturx-laravel-rust

**French e-invoicing for [Laravel Rust](https://laravel.com/rust).**<br>
Factur-X / ZUGFeRD PDF/A-3 invoices, checked against EN 16931 and the official French rules before they exist,<br>
sent through your plateforme agréée (AFNOR XP Z12-013), with e-reporting and life-cycle statuses.

[![CI](https://img.shields.io/github/actions/workflow/status/Antoine-Collard/facturx-laravel-rust/ci.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=CI)](https://github.com/Antoine-Collard/facturx-laravel-rust/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/facturx-laravel-rust?style=for-the-badge&logo=rust&color=dea584)](https://crates.io/crates/facturx-laravel-rust)
[![docs.rs](https://img.shields.io/docsrs/facturx-laravel-rust?style=for-the-badge&logo=docsdotrs)](https://docs.rs/facturx-laravel-rust)
[![MIT](https://img.shields.io/crates/l/facturx-laravel-rust?style=for-the-badge&color=blue)](LICENSE.md)

![Factur-X EN 16931](https://img.shields.io/badge/Factur--X-EN_16931-0b7285?style=flat-square)
![FNFE-MPE FR CTC 1.4.0.04](https://img.shields.io/badge/French_rules-FR_CTC_1.4.0.04_%C2%B7_0_findings-2b8a3e?style=flat-square)
![PDF/A-3b](https://img.shields.io/badge/PDF%2FA--3b-veraPDF_valid-2b8a3e?style=flat-square)
![MSRV 1.99](https://img.shields.io/badge/MSRV-1.99-555?style=flat-square&logo=rust)

**English** · [Français](README.fr.md)

<img src=".github/assets/invoice.png" alt="An invoice rendered by facturx-laravel-rust: a Factur-X PDF/A-3 with its EN 16931 XML embedded" width="560">

<sub>A real output of <code>cargo run --example demo</code>: the PDF carries its EN 16931 XML.</sub>

</div>

---

## Contents

- [Why](#why)
  - [Built on en16931, not instead of it](#built-on-en16931-not-instead-of-it)
- [Features](#features)
- [Quick start](#quick-start)
- [Guides](#guides)
  - [Build an invoice and read its totals](#build-an-invoice-and-read-its-totals)
  - [Credit notes and deposits](#credit-notes-and-deposits)
  - [Discounts](#discounts)
  - [VAT cases](#vat-cases)
  - [Subscriptions: period, direct debit, card](#subscriptions-period-direct-debit-card)
  - [Marketplaces, mandates, self-billing](#marketplaces-mandates-self-billing)
  - [Plateforme agréée](#plateforme-agréée)
  - [E-reporting and life-cycle statuses](#e-reporting-and-life-cycle-statuses)
  - [Gap-free numbering](#gap-free-numbering)
  - [Archive and mail](#archive-and-mail)
  - [Received invoices](#received-invoices)
  - [The official French rules](#the-official-french-rules)
  - [Layout](#layout)
  - [Errors](#errors)
  - [A complete application](#a-complete-application)
- [What is checked](#what-is-checked)
- [Standards and compliance](#standards-and-compliance)
  - [Check it yourself](#check-it-yourself)
- [Feature flags](#feature-flags)
- [For coding agents](#for-coding-agents)
- [Testing](#testing)
- [Scope](#scope)
- [License](#license)

## Why

The French e-invoicing reform has businesses exchange structured invoices. Factur-X is the
friendliest format: a PDF a person reads, carrying the EN 16931 XML a platform reads. Getting it
right means SIREN checks, mandatory mentions, VAT cases, French codes in the XML, and a PDF/A-3
that validators accept.

This crate does all of that from one call in a [Laravel Rust](https://laravel.com/rust)
(`laravel-rust`) application. An invoice that would be rejected is never produced. The API is in
English; everything a customer or an accountant reads (mentions, error messages, the mail) is in
French.

### Built on en16931, not instead of it

The EN 16931 model, the CII writer and the Factur-X container come from
[`en16931`](https://crates.io/crates/en16931) and
[`en16931-formats`](https://crates.io/crates/en16931-formats), the established Rust crates for
EN 16931 (about 15,000 downloads each in December 2026). This crate pins them and does not
reimplement them. It adds the French layer, which `en16931-formats` alone leaves to you:

| With `en16931-formats` alone, you write | Here |
|---|---|
| The PDF/A-3b a person reads, with the French mentions | Rendered with Typst, mentions included, veraPDF-valid |
| The French rules: SIREN and SIRET keys, BR-FR codes, VAT cases, the PMT, PMD and AAB notes | Checked before the invoice exists; FR CTC schematron, 0 findings |
| Gap-free numbering, safe under concurrent requests | A database sequence, tested on MySQL, MariaDB and PostgreSQL |
| The plateforme agréée client (AFNOR XP Z12-013) | Send, acknowledgements, search, download, directory |
| E-reporting (flux 10) and life-cycle statuses (CDAR) | Written, and read back |
| Credit notes, deposits, subscriptions, self-billing, foreign currencies | Built in |

To parse, convert or validate UBL, CII or ZUGFeRD files without a framework or a PDF, use
`en16931-formats` directly. The PDF is rendered with [Typst](https://typst.app), by code adapted
from [`typst-laravel`](https://crates.io/crates/typst-laravel).

## Features

| Feature | What you get |
|---|---|
| 🧾 **Factur-X in one call** | A PDF/A-3b with its EN 16931 CII XML, rendered in-process with Typst, without Chrome. |
| 📜 **French mentions, written for you** | Nature of the operations, early-payment discount, late penalties, the 40 € recovery indemnity for business customers, the art. 293 B franchise, reverse charge, VAT on debits (also in the XML, BT-8). |
| 🔎 **Checked before it exists** | SIREN, SIRET and French VAT numbers, the French `FR-*` rules, then EN 16931. A refused invoice answers 422 with `?`. |
| 🔢 **One source of truth** | Totals and VAT computed once, per rate, in fixed-point decimals: the PDF prints the numbers the XML carries. |
| 🧮 **Every document type** | Invoices, credit notes (avoirs), deposit invoices (acomptes) and final invoices, discounts per line or per invoice. |
| 🔁 **Subscriptions** | The invoicing period and the contract, payment by SEPA direct debit (mandate, creditor identifier) or bank card. |
| 🏪 **Marketplaces and mandates** | Paid through a marketplace (payee BG-10), issued by a third party under a billing mandate, self-billing (389, 261, 500). Invoices in any currency, VAT in euros. |
| 📡 **Your plateforme agréée** | The AFNOR XP Z12-013 API (June 2026 edition, the platforms formerly called PDP): send, follow the acknowledgement, collect received invoices and statuses, query the directory. OAuth2 or token. |
| 📊 **E-reporting and statuses** | E-reporting (ereporting, flux 10: B2C sales per day, international invoices, payments) and CDAR statuses (212 Encaissée, 210 Refusée…), passing the official rules. |
| 🗂️ **Gap-free numbering** | `F-2026-00042`, in your database, safe under concurrent requests on MySQL, MariaDB and PostgreSQL. |
| 📬 **Archive and mail** | File the PDF on a Laravel disk, send it in French. |
| 📥 **Received invoices** | Factur-X, ZUGFeRD, CII or UBL, checked against EN 16931 and the French rules, and against the official FNFE-MPE schematron with `official-rules`. |
| 🧪 **A fake for tests** | `FacturX::fake()` runs every check and records instead of rendering. |
| 🤖 **Ready for coding agents** | Stable error codes with a fix, an `llms.txt` index and an installable skill. |

## Quick start

**1. Install**

```shell
cargo add facturx-laravel-rust             # features: `pdf` (default), `database`, `official-rules`
# then, to collect by direct debit: FACTURX_SEPA_CREDITOR_ID in .env (docs/subscriptions.md)
cargo add rust_decimal --features macros   # the dec! macro of the examples
```

**2. Register the provider** in `src/app.rs`:

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(facturx_laravel_rust::FacturXServiceProvider);
    })
```

**3. Describe the seller** in `.env` (every variable and its default: [docs/setup.md](docs/setup.md)):

```dotenv
FACTURX_SELLER_NAME="Atelier Exemple SAS"
FACTURX_SELLER_SIREN=111111118
FACTURX_SELLER_VAT_NUMBER=FR44111111118
FACTURX_SELLER_STREET="12 rue des Lilas"
FACTURX_SELLER_POST_CODE=69003
FACTURX_SELLER_CITY="Lyon"
FACTURX_IBAN=FR7630006000011234567890189
```

**4. Issue an invoice** from a handler:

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

That is a Factur-X invoice, profile EN 16931 only, with its French mentions, validated.

## Guides

Each guide has a page in `docs/` (index: [docs/llms.txt](docs/llms.txt)) and a compiled program in
`examples/`.

### Build an invoice and read its totals

[docs/issue.md](docs/issue.md): a refused invoice answers 422 with `?`; `Invoice` deserializes from
JSON.

```rust
let prepared = facturx.prepare(&invoice)?;     // every check, once
let xml = facturx.xml(&invoice)?;              // the CII XML alone
let due = prepared.invoice().totals.due.into_decimal();
```

### Credit notes and deposits

[docs/credit-notes-and-deposits.md](docs/credit-notes-and-deposits.md)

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

A final invoice names every deposit invoice it deducts in BG-3.

### Discounts

[docs/discounts.md](docs/discounts.md)

```rust
Line::new("Conseil", dec!(3), dec!(450), dec!(20)).discount(Discount::percent(dec!(10)).reason("Remise fidélité"))
invoice.discount(Discount::percent(dec!(5)).reason("Remise partenaire")) // whole invoice, per VAT rate
```

### VAT cases

[docs/vat-regimes.md](docs/vat-regimes.md)

| Case | How |
|---|---|
| Franchise (art. 293 B) | `FACTURX_VAT_FRANCHISE=true`, every line at 0 % |
| VAT on debits | `FACTURX_VAT_ON_DEBITS=true` |
| Reverse charge (France) | `.exemption(Exemption::reverse_charge())` |
| Service to a business elsewhere in the EU | `.exemption(Exemption::eu_reverse_charge())` |
| Intra-community supply of goods | `.exemption(Exemption::intra_community())`, with `.delivered_to(address).delivered_on(date)` |
| Export | `.exemption(Exemption::export())` |

A line at 0 % outside the franchise needs a reason: the crate refuses it otherwise.

### Subscriptions: period, direct debit, card

[docs/subscriptions.md](docs/subscriptions.md)

```rust
let invoice = Invoice::new(number, date, customer)
    .nature(Nature::Services)
    .line(Line::new("Abonnement Pro, décembre", dec!(1), dec!(49), dec!(20)))
    .contract("ABO-0007")                       // BT-12
    .period(first_of_month, last_of_month)           // BG-14, printed « Période »
    .payment(Payment::direct_debit("MANDAT-0007", customer_iban)); // FACTURX_SEPA_CREDITOR_ID
// or, charged at checkout: .paid(total).due(charged_on).payment(Payment::card_ending("4242"))
```

| Payment | XML | Printed |
|---|---|---|
| none, or `Payment::Transfer` | code `58`, your IBAN | IBAN, BIC, reference to quote |
| `Payment::direct_debit(mandate, iban)` | code `59`, mandate, creditor identifier, account | debit date, account masked, mandate, creditor identifier |
| `Payment::card_ending("4242")` | code `48`, last four digits | « Payée par carte bancaire ···· 4242 » |
| `Payment::intermediary("Place SAS", Some(siren))` | code `57`, payee BG-10 | « Facture acquittée le … via Place SAS » |

### Marketplaces, mandates, self-billing

[docs/marketplaces.md](docs/marketplaces.md), cases 17a, 19a and 19b of XP Z12-014 annex A.

```rust
// Sold on a marketplace that collected the payment: it is the payee.
invoice.paid(total).due(paid_on).payment(Payment::intermediary("Place SAS", Some("333333334")));
// Issued by a third party in your name, under a billing mandate.
invoice.issued_by("Place SAS"); // « Facture établie par Place SAS au nom et pour le compte de … »
// Self-billing: your company buys and issues for its supplier, the service's seller.
FacturX::new(supplier, settings).pdf(&invoice.self_billed()).await?; // 389, « Autofacturation »
// In US dollars: the ECB's rate on the day VAT is due, and the VAT total is also given in euros.
invoice.currency("USD").exchange_rate(dec!(1.0823));
```

One application can invoice for several sellers (a SaaS, a marketplace): build one service per
seller with `FacturX::new(seller, settings)` instead of the `.env` one, each with its own number
prefixes ([docs/setup.md](docs/setup.md#several-sellers)).

### Plateforme agréée

[docs/platform.md](docs/platform.md): the AFNOR XP Z12-013 API (June 2026 edition, OpenAPI
annexes A and B version 1.3.0), configured by `FACTURX_PLATFORM_*`, and tested on the sandbox of
SUPER PDP, a registered plateforme agréée. Ask your platform whether it offers this API: no rule
obliges it to.

```rust
let sent = platform.send(&Document::invoice(&pdf)).await?;       // POST /v1/flows, with its SHA-256
let flow = platform.flow(&sent.flow_id).await?;                   // Pending, Ok, or Error and why
let received = platform.search(&FlowQuery::received_invoices().updated_after(last_seen)).await?;
let bytes = platform.download(&received[0].flow_id, DocType::Original).await?;
let lines = platform.directory_lines("222222226", None).await?;   // where a company receives
```

`laravel facturx:send <file>`, `facturx:flow <id>`, `facturx:received [--since=..] [--statuses]`.

### E-reporting and life-cycle statuses

[docs/ereporting.md](docs/ereporting.md) and [docs/statuses.md](docs/statuses.md). Some
platforms build the e-reporting from what you send them: ask yours before producing the files.
The « Encaissée » status is owed only for services whose VAT is due on payment: a seller of
goods, or under VAT on debits, sends none.

```rust
let mut report = TransactionsReport::new(declarant, sender, start, end);
report.invoice(facturx.prepare(&b2c_sale)?.invoice())?;   // summed in its day, category and rate
report.invoice(facturx.prepare(&to_germany)?.invoice())?; // block 10.1, invoice by invoice
let flux10 = report.xml()?;

let collected = Status::collected(prepared.invoice(), paid_on)?.platform("0042").xml()?; // 212
let refused = Status::refused(received, today, "TX_TVA_ERR", "Taux erroné").platform("0042"); // 210
```

### Gap-free numbering

[docs/numbering.md](docs/numbering.md), feature `database`: take the number in the transaction
that saves the invoice.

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

### Archive and mail

[docs/archive-and-mail.md](docs/archive-and-mail.md)

```rust
let path = facturx.archive(&pdf).await?;         // factures/2026/F-2026-00042.pdf, refused if already there
facturx.mail(&pdf, "compta@globex.fr").await?;   // the PDF attached, in French
```

### Received invoices

[docs/receive.md](docs/receive.md): Factur-X, ZUGFeRD, CII or UBL; or
`laravel facturx:check storage/inbox/facture.pdf`.

```rust
let inspection = FacturX::inspect(&bytes);
println!("{inspection}"); // the EN 16931 report, then the French findings with their codes
let acceptable = inspection.is_acceptable();
```

### The official French rules

Feature `official-rules`: the FNFE-MPE schematron FR CTC 1.4.0.04 (XP Z12-012) on received
invoices, in pure Rust with [`einvoice-validator`](https://crates.io/crates/einvoice-validator),
no Java. The FNFE-MPE does not allow redistribution, so the rules are downloaded once, checked
against a pinned SHA-256.

```shell
laravel facturx:rules                          # once, at deployment
laravel facturx:check --official facture.pdf
```

```rust
let inspection = OfficialRules::load()?.inspect(&bytes); // or inject OfficialRules
```

The FNFE-MPE publishes these rules as XSLT compiled for Saxon. CI runs them with Saxon-HE and with
`einvoice-validator` on the conformance invoices and on variants broken one French rule at a time,
and requires the same findings from both, rule by rule.

### Layout

[docs/issue.md](docs/issue.md): `laravel facturx:template` copies the Typst template to
`resources/pdf/facturx/invoice.typ`, and from then on that copy is rendered.

### Errors

[docs/errors.md](docs/errors.md): every message starts with a stable code (`[FX-NO-LINES]`,
`[FR-BUYER-SIREN]`, `Error::code()`) and a French finding ends with an `À faire :` line, so that a
person or an agent can correct the invoice and retry.

### A complete application

[demo/](demo/): a Laravel Rust shop on SQLite that invoices its orders with this package. It
issues each order's invoice once with a gap-free number, archives the PDF, sends it to the
plateforme agréée, declares a paid invoice of services « Encaissée », and brings back supplier
invoices and life-cycle statuses. Its tests fake the platform.

## What is checked

French rules, on top of the EN 16931 rules of `en16931`. An invoice you issue is held to all of
them; a received invoice to all but `FR-CREDIT-NOTE`, when its seller or buyer is French.

| Code | Rule |
|---|---|
| `FR-SELLER-SIREN` | Present (BT-30, scheme `0002`), with a valid check digit |
| `FR-SELLER-SIRET` | Valid (BT-29, scheme `0009`) and of that SIREN |
| `FR-SELLER-VAT` | Present on an invoice that charges VAT, with the right key and SIREN |
| `FR-BUYER-SIREN` | A French business customer has a valid one |
| `FR-BUYER-VAT` | The customer's French VAT number has the right key and SIREN |
| `FR-DUE-DATE` | An invoice with an amount due states its due date or payment terms (it can only fire on received invoices: an invoice you issue always gets one) |
| `FR-FRANCHISE` | An invoice under the franchise charges no VAT |
| `FR-CREDIT-NOTE` | A credit note cites the invoice it corrects and its date |
| `FR-CURRENCY` | An invoice in another currency gives its VAT total in euros (BT-6, BT-111) |
| `FR-NUMBER`, `FR-VAT-RATE`, `FR-DECIMALS`, `FR-DATE` | The invoice number format, the VAT rates, the decimals of quantities and prices, the years |
| `FR-SELLER-ADDRESS`, `FR-BUYER-ADDRESS` | The electronic addresses (scheme 0225, from the SIREN) of the French B2B flow |

These are this crate's own checks, not the full "BR-FR" schematron of the French flow (published by
the FNFE-MPE with the XP Z12-012 standard). What you issue is also validated against that schematron
in CI (below). `FacturX::inspect` checks a received invoice with the `FR-*` rules only; with the
feature `official-rules`, `OfficialRules::inspect` runs the schematron FR CTC 1.4.0.04 on it too.

## Standards and compliance

- EN 16931-1:2017+A1:2019, embedded as Factur-X profile EN 16931 (`factur-x.xml`,
  `/AFRelationship /Alternative`, Factur-X XMP) in a PDF/A-3b.
- Issued invoices carry what the French B2B flow requires (FNFE-MPE schematron "BR-FR Flux 2", XP
  Z12-012): electronic addresses BT-34 and BT-49 (scheme 0225), the treatment note `BAR` (`B2B`,
  `B2BINT`, `B2C`), the billing framework BT-23 (`B1`/`S1`/`M1`, `B2`/`S2`/`M2` already paid,
  `B4`/`S4`/`M4` after a deposit), and the mentions `AAB`, `PMD` and `PMT` as EN 16931 notes
  (BT-22).
- Validated in CI, one PDF per case, with no finding at all:

  | Validator | What it checks |
  |---|---|
  | [Mustang](https://github.com/ZUGFeRD/mustangproject) 2.26.0 | veraPDF (PDF/A-3b), the Factur-X 1.09.2 schematron, BR-FR Flux 2 v1.3.0 |
  | [einvoice-validator](https://crates.io/crates/einvoice-validator) 0.4.0 | The version in force since October 2026: the FNFE-MPE schematron FR CTC 1.4.0.04 (rule sets `fr-ctc-factur-x-en16931` and `fr-ctc-cii-en16931`) |
  | [Saxon-HE](https://www.saxonica.com/) 12.10 | The same FR CTC stylesheets, run by the engine they are compiled for: its findings must equal einvoice-validator's, on these invoices and on variants of them broken one French rule at a time |

  The cases: the demo invoice above, goods with delivery, mixed goods and services, Réunion, a
  private customer, a credit note, a deposit, a credit note on a deposit, a final invoice after one and
  after two deposits, the franchise, an intra-community supply, an EU reverse charge, a French
  reverse charge, VAT on debits, an invoice paid in full, a subscription collected by direct debit,
  a subscription paid by card, an invoice paid through a marketplace, one issued under a billing
  mandate, a self-billed invoice and a self-billed credit note.
- E-reporting files (flux 10) and life-cycle statuses (CDAR) pass the FR CTC 1.4.0.04 rule sets
  `fr-ctc-flux10` and `fr-ctc-cdar` (which checks the CDAR D22B XSD) with no finding, in CI; the
  flux 10 files also pass the DGFiP's XSD (external specifications v3.2).
- The platform client follows the OpenAPI of XP Z12-013, June 2026 edition (annexes A and B,
  version 1.3.0, as the FNFE-MPE publishes them); it is tested against a platform faked from them,
  and ran on the sandbox of SUPER PDP, a registered plateforme agréée: an invoice sent, accepted,
  received and read back by the buyer, its refusal (210) and collection (212) statuses accepted,
  and the directory read ([docs/platform.md](docs/platform.md#tested-on-a-real-platform)).

### Check it yourself

- **Every release carries its proof.** Each version is published by GitHub Actions from its tag,
  and only once every document it issues has passed the validators above. The
  [release](https://github.com/Antoine-Collard/facturx-laravel-rust/releases/latest) attaches
  `validation-reports-vX.Y.Z.zip`: every PDF, XML, e-reporting file and status validated, the
  report of each validator on each of them, and a `SUMMARY.md`. The release notes link to the
  workflow run that made them, whose logs are public.
- **The reports are signed by the run that made them.** From version 0.5.3, the zip carries a
  GitHub build-provenance attestation:
  `gh attestation verify validation-reports-vX.Y.Z.zip --repo Antoine-Collard/facturx-laravel-rust`
  proves it came out of the release workflow, from the tag, and was not made by hand.
- **Every commit runs them again**:
  [CI runs](https://github.com/Antoine-Collard/facturx-laravel-rust/actions/workflows/ci.yml),
  Mustang, FR CTC and Saxon-HE included.
- **What crates.io serves is that commit**: the crate is published through crates.io's trusted
  publishing, from the tagged commit and no one's machine
  ([workflow](https://github.com/Antoine-Collard/facturx-laravel-rust/blob/main/.github/workflows/release.yml)).
- **Run them yourself** with `.github/validation-reports.sh <directory>` from a clone: it needs
  `einvoice-validate`, Java 21, Mustang and Saxon-HE, as the workflow installs them.

## Feature flags

| Feature | Default | Gates |
|---|---|---|
| `pdf` | yes | `FacturX::pdf`, `pdf_with`, `archive`, `mail`, `InvoicePdf` and the Typst rendering |
| `database` | no | `FacturX::next_number` and the migration of the `facturx_sequences` table |
| `official-rules` | no | `OfficialRules` and `laravel facturx:rules`: the official French rules on received invoices |

Without `pdf`, `prepare`, `xml`, `embed` and `inspect` remain. An application that only receives
invoices needs no rendering: `default-features = false, features = ["official-rules"]`.

## For coding agents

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

## Scope

It produces, checks and sends invoices, e-reporting and statuses. Out of scope: the MINIMUM,
BASIC and EXTENDED profiles (no factor, several payees or structured third-party invoicer), and
platforms that only have their own API. The full list is in [docs/setup.md](docs/setup.md).

## License

MIT
