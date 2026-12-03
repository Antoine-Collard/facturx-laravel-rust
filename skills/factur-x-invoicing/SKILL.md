---
name: factur-x-invoicing
description: Use this when a Laravel Rust application has to issue French e-invoices (factures électroniques) as Factur-X PDF/A-3, with avoirs, acomptes, subscriptions paid by SEPA direct debit or card, marketplaces, billing mandates and self-billing, foreign currencies, gap-free numbering and French VAT cases; send them to a plateforme agréée (AFNOR XP Z12-013) and collect received invoices; write e-reporting (flux 10) or life-cycle statuses (Encaissée, Refusée); check a received invoice; or fix an error code starting with FX- or FR-. It documents the facturx-laravel-rust crate.
---

# Factur-X invoicing with facturx-laravel-rust

The crate issues Factur-X PDF/A-3 invoices carrying the EN 16931 CII XML (profile EN 16931 only), checks the French rules before anything is issued, and inspects received invoices. It talks to the application's plateforme agréée through the AFNOR XP Z12-013 API, and writes e-reporting files and life-cycle statuses that pass the official rules.

## Find the right page

Read the page of the task in `references/`; the index is `references/llms.txt`. The package repository has no `references/` folder: `laravel facturx:skill` creates it with the docs pages of the installed version, and `laravel facturx:docs` prints where those docs live.

| Task | Page |
|---|---|
| Install, features, `.env` variables | `references/setup.md` |
| Build and issue an invoice, totals, web handler | `references/issue.md` |
| Avoir (credit note), acompte (deposit) and the final invoice | `references/credit-notes-and-deposits.md` |
| Discounts on a line or the whole invoice | `references/discounts.md` |
| Franchise art. 293 B, reverse charge, intra-community, export, VAT on debits | `references/vat-regimes.md` |
| Subscriptions: invoicing period, contract, SEPA direct debit, bank card | `references/subscriptions.md` |
| Marketplace payee, billing mandate, self-billing (autofacturation) | `references/marketplaces.md` |
| Send to the plateforme agréée, acknowledgements, received invoices, directory | `references/platform.md` |
| E-reporting: B2C sales, international invoices, payments | `references/ereporting.md` |
| Life-cycle statuses: Encaissée, Refusée… | `references/statuses.md` |
| Gap-free numbers | `references/numbering.md` |
| Archive and mail the PDF | `references/archive-and-mail.md` |
| Check a received invoice | `references/receive.md` |
| Tests: `FacturX::fake()` | `references/testing.md` |
| An error code `FX-…` or `FR-…` | `references/errors.md` |

`scripts/docs-path.sh` prints where the docs of the installed version are; on Windows, or without a shell, `laravel facturx:docs --path` does the same.

## Rules that hold everywhere

- Every document says what it sells: `.nature(Nature::Goods)`, `Nature::Services` or `Nature::Mixed` (`FX-NATURE` without it). A good that only goes with a service follows the service.
- Numbers are written `F-2026-00042`: prefix, year, five digits; `FacturX::next_number` hands them out (feature `database`), inside the transaction that saves the invoice, with `facturx.prepare(&invoice)?` before the commit so a refused invoice gives its number back.
- A French business customer must have a valid SIREN. The seller VAT number is required on any invoice that charges VAT, and on a reverse charge, an intra-community supply or an export.
- A final invoice takes a deposit back with `.deducts_deposit(number, date, amount_before_vat, rate)`, never with `.paid(..)`, which would declare the deposit's VAT twice.
- An invoice in another currency than the euro gives `.exchange_rate(rate)`, the ECB's; an avoir gives the number and the date of the invoice it corrects.
- A sale between two French businesses is an invoice sent to the platform; a sale to a private person or to a business abroad goes to e-reporting (`TransactionsReport::invoice`), never both.
- The electronic addresses of the French B2B flow (scheme 0225) are the SIRENs by default; set `FACTURX_SELLER_ELECTRONIC_ADDRESS` or `Customer::electronic_address(..)` only when the e-invoicing directory lists another address, the SIREN followed by `_` (`SIREN_SIRET`, `SIREN_SUFFIXE`…).
- Invoices to a private person (`Customer::person`) or a business abroad are outside the B2B flow: give the customer's `.email(..)`, which the invoice carries as its electronic address; a note says the recovery indemnity does not apply to a private person.
- An invoice paid in full gives its payment date with `.due(date)`; a credit note takes neither `.paid(..)` nor `.due(..)`.
- A line at 0 % outside the franchise needs `.exemption(..)`.
- `archive` refuses to write over an archived invoice: issue an avoir, then a new invoice.
- Every error starts with a code (`Error::code()`) and ends with an `À faire :` line: apply it, then retry.
- Tests use `app.swap(FacturX::fake())`; `archive` and `mail` also need `laravel::storage::fake("local")` and `laravel::mail::fake()`.

Run `laravel facturx:check <file>` on a received invoice. When it must meet every rule of the French flow (the official BR-FR schematron of the FNFE-MPE), enable the feature `official-rules`, run `laravel facturx:rules` once, then use `OfficialRules::inspect` (`references/receive.md`).
