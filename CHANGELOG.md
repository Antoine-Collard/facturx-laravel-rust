# Changelog

## 0.6.0 (2026-12-17)

For Laravel Rust 0.4. Applications on Laravel Rust 0.2 stay on 0.5.

- Breaking: `laravel-rust` 0.4. The migration of the `facturx_sequences` table takes its
  `Transaction`; the table itself does not change, and a database already migrated has nothing to
  run.
- Breaking: `en16931` and `en16931-formats` 0.13, which this crate re-exports.
- The validation reports attached to the release carry a GitHub build-provenance attestation.

## 0.5.2 (2026-12-04)

Three gaps a code review found: a count e-reporting could not give, a search that could drop flows
without a word, and a conclusion that did not say what was not checked.

- `TransactionsReport::day_count`: how many sales a day's totals gather (`TransactionsCount`),
  such as the tickets of a till's Z report. Until now only invoices were counted.
- `Platform::search` and `directory_lines` fail with the new `FX-PLATFORM-SEARCH` beyond 10,000
  results, instead of returning the first 10,000 as if they were all.
- The conclusion of `FacturX::inspect` on an acceptable invoice says that the official schematron
  did not run, and how to run it (`OfficialRules::inspect`).
- The crates.io description says how every release is validated and where the platform client
  was tested.

## 0.5.1 (2026-12-04)

The report of a received invoice says first whether to refuse it. No change to the API.

- `Inspection`'s report starts with its conclusion, such as `Conclusion : facture à refuser : 1
  anomalie aux règles françaises.`: the EN 16931 report that follows says `recommendation: accept`
  for an invoice the French rules refuse, which read as an acceptance. Seen on the invoices of the
  SUPER PDP sandbox, whose seller SIREN has a wrong check digit.
- The demo application was tried on the SUPER PDP sandbox (`demo/README.md`), and keeps an invoice
  the platform refuses issued, to send it again.

## 0.5.0 (2026-12-04)

For Laravel Rust 0.2. Applications on Laravel Rust 0.1 stay on 0.4.

- `laravel-rust` 0.2: the package's migration is declared at module level, as 0.2 requires.
- The PDF is rendered by the package itself, with Typst, by code adapted from `typst-laravel`
  (MIT): that crate still requires Laravel Rust 0.1, and the package no longer waits on it to
  follow each release of the framework.
- `status::Received::read`: reads a life-cycle status the platform delivers (the invoice, the
  code, who set it, the reason and comment), such as a 210 from the buyer or a 213 « Rejetée »
  naming the rule broken. New code `FX-STATUS-READ`.
- `demo/`: a Laravel Rust shop on SQLite that issues, archives, sends, declares collected and
  syncs its invoices with the package, tested against a faked platform. Not part of the crate.
- Breaking: `FacturX::pdf_with` takes a `facturx_laravel_rust::Typst` (`Typst::new(directory)`,
  `Typst::fake()`), in place of `typst_laravel::Typst`.

## 0.4.3 (2026-12-03)

Every release published from its tag, with its validation reports. No change to the API.

- `.github/workflows/release.yml`: a `vX.Y.Z` tag validates every document the package issues
  (Mustang, the FR CTC rule sets, Saxon-HE against einvoice-validator), publishes on crates.io
  through trusted publishing (no token stored), and creates the GitHub release with
  `validation-reports-vX.Y.Z.zip`: every file validated and every validator's report on it.
- `.github/validation-reports.sh` writes those reports, and runs from a clone too.
- The README says how to check all of it yourself; CONTRIBUTING.md how to release.

## 0.4.2 (2026-12-03)

The platform client, run on a real plateforme agréée.

- Tested on the sandbox of SUPER PDP through its XP Z12-013 API: an invoice sent and accepted,
  received, downloaded and read back by the buyer; the buyer's 210 « Refusée » and the seller's
  212 « Encaissée » accepted, the seller receiving the whole life cycle (200 to 203, then 210);
  the directory read. `docs/platform.md` says what it taught, such as where the reason of a
  refused flow is (a 213 « Rejetée » status, not the acknowledgement).
- `ProcessingRule` gains the four values of the norm it lacked: `B2GInt`, `B2GOutOfScope`,
  `NotApplicable` and `Undefined`. A status or an e-reporting file is now sent as
  `NotApplicable`, the value the norm gives flows that are not invoices, and the one SUPER PDP
  requires for them.

## 0.4.1 (2026-12-03)

Documentation, and laravel-rust 0.1.5. No change to the API.

- The platform client's norm is named exactly: XP Z12-013, June 2026 edition, OpenAPI annexes
  A and B version 1.3.0 (clients for the earlier 1.2.0 annexes differ). The docs say it has not
  run against a real platform yet.
- `docs/setup.md` shows how to invoice for several sellers (SaaS, marketplace): one service per
  seller, each with its own number series.
- `docs/ereporting.md` says to ask the platform first, and when payments are owed;
  `docs/statuses.md` says a seller of goods sends no « Encaissée » status.
- The README shows an invoice in another currency with its exchange rate.
- Tested with laravel-rust 0.1.5 (the dependency stays `^0.1.4`); the lockfile takes 0.1.5.

## 0.4.0 (2026-12-03)

The plateforme agréée, e-reporting, life-cycle statuses, marketplaces and foreign currencies.

- `platform::Platform`: the application's plateforme agréée through the AFNOR XP Z12-013 API
  (OpenAPI annexes A and B, v1.3.0). `send` a Factur-X PDF, CII, UBL, CDAR status or e-reporting
  file (multipart, with its SHA-256), `flow` for its acknowledgement, `search` with every cursor
  followed (`FlowQuery::received_invoices`, `received_statuses`, `tracking_id`,
  `updated_after`), `download`, `directory_lines`, `subscribe` and `unsubscribe` webhooks. A
  bearer token, or an OAuth2 client whose token is kept until it expires. Configured by the new
  `FACTURX_PLATFORM_*` variables and registered in the container; commands `facturx:send`,
  `facturx:flow` and `facturx:received`.
- `ereporting::TransactionsReport` and `ereporting::PaymentsReport`: e-reporting flux 10 (DGFiP
  external specifications v3.2). B2C sales summed per day, currency, category and rate (`TLB1`,
  `TPS1`, `TNT1`, `TMA1`), international invoices one by one (block 10.1), payments of both per
  rate, corrective reports.
- `status::Status`: life-cycle statuses as CDAR D22B messages: 212 Encaissée (amount per rate),
  210 Refusée (reason and comment), and 204 to 209 and 211.
- `OfficialRules::check` runs the FR CTC rule sets `fr-ctc-flux10` and `fr-ctc-cdar` on a report or a
  status.
- `Payment::intermediary(name, siren)`: an invoice paid through a marketplace, payee BG-10, code
  `57`. `Invoice::issued_by(..)`: issued by a third party under a billing mandate.
  `Invoice::self_billed()`: self-billing, types 389, 261 and 500, « Autofacturation ».
- `Invoice::exchange_rate(..)`: an invoice in another currency than the euro, with its VAT total
  in euros (BT-6, BT-111), printed.
- CI validates the reports and statuses of `examples/reporting.rs` with the official rules, and
  four new conformance cases (marketplace, mandate, self-billed invoice and credit note) with
  Mustang and FR CTC, with no finding.
- New pages `platform.md`, `ereporting.md`, `statuses.md`, `marketplaces.md`; the skill installs
  them, and `subscriptions.md`, which it missed.
- New codes `FX-PLATFORM`, `FX-PLATFORM-CONFIG`, `FX-PLATFORM-AUTH`, `FX-PLATFORM-SYNTAX`,
  `FX-PLATFORM-READ`, `FX-REPORT-*`, `FX-STATUS-*`, `FX-SELF-BILLED`, `FX-EXCHANGE-RATE`; new
  `Error::Platform` and `Error::Report` variants.
- Breaking: `Invoice` gains public fields (`self_billed`, `issued_by`, `exchange_rate`),
  `FacturXConfig` the platform's, and `Payment` and `Error` new variants.

## 0.3.0 (2026-12-03)

Subscriptions, and the official French rules checked against the reference engine.

- `Invoice::period(start, end)`: the invoicing period (BG-14), printed in place of the date of
  service. `Invoice::contract(..)`: the contract reference (BT-12).
- `Invoice::payment(..)` with `Payment::direct_debit(mandate, debtor_iban)`, a SEPA direct debit
  (code `59`, mandate BT-89, creditor identifier BT-90 from the new `FACTURX_SEPA_CREDITOR_ID`,
  account debited BT-91, printed masked), and `Payment::card()` or `Payment::card_ending("4242")`
  (code `48`, BT-87), charged or to charge. `Payment::Transfer` remains the default.
- New codes `FX-PERIOD`, `FX-PAYMENT`, `FX-CREDITOR-ID`, `FX-MANDATE`, `FX-DEBTOR-IBAN`, `FX-CARD`
  and `FX-BOOT-CREDITOR-ID`; `FR-DATE` covers the period; `FX-KIND` refuses a payment on a credit
  note. A new page, `docs/subscriptions.md`.
- Two conformance cases, a subscription collected by direct debit and one paid by card, validated
  in CI by Mustang and FR CTC 1.4.0.04 with no finding.
- CI runs the FR CTC 1.4.0.04 stylesheets with Saxon-HE 12.10 and with `einvoice-validator`, which
  `OfficialRules` uses, on the conformance invoices and on variants broken one French rule at a
  time, and requires the same findings from both (`.github/differential.py`).
- `examples/conformance.rs` also writes the XML of each case to `target/conformance/xml`.
- Breaking: `Invoice` and `Seller` gain public fields (`contract`, `period`, `payment`,
  `sepa_creditor_id`); code that builds them field by field adds them, or uses
  `..Default::default()` on `Seller`.

## 0.2.1 (2026-12-03)

Documentation only, no code change.

- The README is reorganised: a table of contents, a features table, a quick start in four steps,
  guides by task, the `FR-*` rules and the CI validators as tables, and a render of the demo
  invoice.
- A French README, `README.fr.md`, on GitHub.

## 0.2.0 (2026-12-03)

- Breaking: `en16931` and `en16931-formats` 0.12, which this crate re-exports (`en16931`,
  `en16931_formats`, `Inspection::received`). Their changes are listed in their changelog (Peppol
  BIS Billing 3.1.0 among them).
- A final invoice names every deposit invoice it deducts in BG-3, in its PDF and in
  `FacturX::xml`, which is now the PDF's `factur-x.xml` byte for byte; the note « Factures
  d'acompte reprises » that stood in for it is gone. A received Factur-X PDF that cites several
  is read. The same XML received alone, as CII, is still held to D16B's single reference by
  `en16931-formats`; the official French rules accept it.

## 0.1.2 (2026-12-03)

- Feature `official-rules`: `OfficialRules::inspect` runs the official rules of the French flow on
  a received invoice, the FNFE-MPE schematron FR CTC 1.4.0.04 (XP Z12-012), with
  `einvoice-validator` (pure Rust, no Java), after the EN 16931 and `FR-*` checks; the findings
  are in `Inspection::official`. The rule set follows the document (Factur-X profile, CII or UBL).
  `laravel facturx:rules` downloads the rules once from fnfe-mpe.org, checked against a pinned
  SHA-256; `laravel facturx:check --official` runs them too. New codes `FX-RULES`,
  `FX-RULES-MISSING` and `FX-RULES-FEATURE`.
- CI validates every issued conformance case against FR CTC 1.4.0.04 (`fr-ctc-factur-x-en16931`
  and `fr-ctc-cii-en16931`), with no finding at all, besides Mustang.
- crates.io: the keyword `e-invoicing` replaces `en16931`, which the description now names.

## 0.1.1 (2026-12-03)

- Fixed: `FR-DECIMALS` counted the decimals of a received invoice's quantities and prices as
  values, so `3.00000` passed though BR-FR-DEC-02 refuses its five decimals. They are now counted
  as written.
- The invoices this crate issues were checked against the French rules in force, FNFE-MPE
  "BR-FR Flux 2" v1.4.0.04, with `einvoice-validator`: every conformance case is valid, with no
  finding.
- The crate documentation lists the `.env` variables, and its examples are compiled and run as
  doctests instead of being marked "not tested".
- What is checked on a received invoice is stated exactly: the `FR-*` rules, not the full "BR-FR"
  schematron, which issued invoices are validated against in CI.
- The "BR-FR Flux 2" schematron is the FNFE-MPE's (XP Z12-012), not the DGFiP's as 0.1.0 said. CI
  validates with its v1.3.0, the one Mustang 2.26.0 ships; v1.4.0.04 is in force since October
  2026.
- crates.io description and keywords name Laravel Rust (`laravel-rust`) and the French term
  (`facture-electronique`).

## 0.1.0 (2026-12-03)

First release.

- Factur-X PDF/A-3b invoices (profile EN 16931) from one call, rendered in-process with Typst, the
  EN 16931 CII XML embedded; validated against EN 16931 before they are issued.
- The French B2B flow (DGFiP schematron "BR-FR Flux 2" v1.3.0): electronic addresses BT-34 and BT-49
  of scheme 0225 from the SIREN (`FACTURX_SELLER_ELECTRONIC_ADDRESS`, `Customer::electronic_address`),
  the treatment note `BAR`, the billing framework BT-23, the mentions `AAB`, `PMD` and `PMT`, the
  invoice number format, the accepted VAT rates, the decimals of quantities and prices, the years,
  and a credit note's reference to the dated invoice it corrects. Invoices are in euros.
- Every document states the nature of its operations, `Nature::Goods`, `Services` or `Mixed`, which
  sets the billing framework BT-23; there is no default (`FX-NATURE`).
- An invoice paid in full (BT-23 `B2`/`S2`/`M2`) states its date of payment as due date, which may
  not follow the invoice, and has no account to pay into.
- VAT on debits is carried in the XML (BT-8) on invoices of services; the early-payment discount
  conditions, the franchise mention and the seller's register entry are configurable.
- Credit notes on deposit invoices (type 503).
- Notes with a subject code (`Invoice::coded_note`), such as `PAI` or `ABU`.
- A French business customer is not given more than the legal payment term (`FX-DUE-DATE-LIMIT`).
- `next_number` takes a number with one upsert, so that requests taking numbers at once queue on the
  series' row; tested on MySQL, MariaDB and PostgreSQL.
- A partial payment is carried in a `PAI` note; several deposit invoices are all named, on their
  lines and in a note. Only the first is in BG-3, and a received invoice citing several is refused,
  until `en16931-formats` carries the fix proposed upstream.
- An invoice paid in full states its payment date; a document with nothing to pay and no payment
  says so.
- France and its overseas departments (`GP`, `MQ`, `GF`, `RE`, `YT`) are French; the B2B
  e-invoicing flow covers mainland France, Guadeloupe, Martinique and Réunion, and sales to
  businesses in French Guiana and Mayotte, where VAT does not apply, are e-reported (`B2BINT`).
- Directory addresses are the SIREN, or the SIREN followed by `_` (`SIREN_SIRET`,
  `SIREN_SUFFIXE`…).
- A private person is told the late interest of the code civil, not the business penalties.
- A customer outside the e-invoicing directory gives its e-mail, carried as its electronic address
  (BT-49).
- The built-in mentions cite the code des impositions sur les biens et services on invoices dated
  from 1 January 2027 (franchise: art. L. 233-3; intra-community supply and export: art. L. 213-12).
- French mentions: nature of the operations and the date of the sale or service, early-payment
  discount, late penalties, recovery indemnity, VAT franchise (art. 293 B), reverse charge, VAT on
  debits.
- SIREN, SIRET, VAT number and IBAN checks; a French business customer must have a SIREN.
- Invoices, credit notes (381) and deposit invoices (386). A final invoice takes its deposits back as
  lines of quantity −1, before VAT and per rate, so it states only the VAT still owed (XP Z12-014,
  annex A, cases 20 and 21).
- Discounts on a line or on the whole invoice, split per VAT rate.
- Gap-free numbering per kind and year in the database (`database` feature); `next_number` works in a
  handler, a command or a scheduled task.
- `archive` files each issued PDF on a storage disk and refuses to write over one; `mail` sends it
  attached.
- `facturx_laravel_rust::today()` is the date in Paris, by the application's clock.
- `FacturX::inspect` and `laravel facturx:check` for received Factur-X, ZUGFeRD, CII and UBL invoices.
- A refused invoice answers 422; every error has a stable code (`FX-…`, `FR-…`) and an `À faire :` line.
- `FacturX::fake()` for applications' tests, numbering in memory.
- `laravel facturx:template` publishes the template; `laravel facturx:skill` installs an agent skill;
  `laravel facturx:docs` prints where the docs of the installed version are.
- `docs/` (one page per task, `llms.txt` index) and `examples/` (one program per task, plus
  `conformance`, which writes one PDF per case for an external validator) ship in the package.
