---
name: factur-x-invoicing
description: Use this when a Laravel Rust application has to issue French e-invoices (factures électroniques) as Factur-X PDF/A-3, with avoirs, acomptes, gap-free numbering and French VAT cases, or has to check a received invoice, or when an error code starting with FX- or FR- needs fixing. It documents the facturx-laravel-rust crate.
---

# Factur-X invoicing with facturx-laravel-rust

The crate issues Factur-X PDF/A-3 invoices carrying the EN 16931 CII XML (profile EN 16931 only), checks the French rules before anything is issued, and inspects received invoices. It does not transmit invoices to a plateforme agréée.

## Find the right page

Read the page of the task in `references/`; the index is `references/llms.txt`. The package repository has no `references/` folder: `laravel facturx:skill` creates it with the docs pages of the installed version, and `laravel facturx:docs` prints where those docs live.

| Task | Page |
|---|---|
| Install, features, `.env` variables | `references/setup.md` |
| Build and issue an invoice, totals, web handler | `references/issue.md` |
| Avoir (credit note), acompte (deposit) and the final invoice | `references/credit-notes-and-deposits.md` |
| Discounts on a line or the whole invoice | `references/discounts.md` |
| Franchise art. 293 B, reverse charge, intra-community, export | `references/vat-regimes.md` |
| Gap-free numbers | `references/numbering.md` |
| Archive and mail the PDF | `references/archive-and-mail.md` |
| Check a received invoice | `references/receive.md` |
| Tests: `FacturX::fake()` | `references/testing.md` |
| An error code `FX-…` or `FR-…` | `references/errors.md` |

`scripts/docs-path.sh` prints where the docs of the installed version are; on Windows, or without a shell, `laravel facturx:docs --path` does the same.

## Rules that hold everywhere

- Numbers are written `F-2026-00042`: prefix, year, five digits; `FacturX::next_number` hands them out (feature `database`).
- A French business customer must have a valid SIREN. The seller VAT number is required on any invoice that charges VAT.
- Invoices are in euros; an avoir gives the number and the date of the invoice it corrects.
- The electronic addresses of the French B2B flow (scheme 0225) are the SIRENs by default; set `FACTURX_SELLER_ELECTRONIC_ADDRESS` or `Customer::electronic_address(..)` only when the e-invoicing directory lists another address, which starts with the SIREN.
- Invoices to a private person (`Customer::person`) are outside the B2B flow: no directory address and no recovery indemnity.
- A line at 0 % outside the franchise needs `.exemption(..)`.
- `archive` refuses to write over an archived invoice: issue an avoir, then a new invoice.
- Every error starts with a code (`Error::code()`) and ends with an `À faire :` line: apply it, then retry.
- Tests use `app.swap(FacturX::fake())`; `archive` and `mail` also need `laravel::storage::fake("local")` and `laravel::mail::fake()`.

Run `laravel facturx:check <file>` on a received invoice.
