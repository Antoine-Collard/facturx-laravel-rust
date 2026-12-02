# Changelog

## 0.1.0 (unreleased)

First release.

- Factur-X PDF/A-3b invoices (profile EN 16931) from one call, rendered in-process with Typst, the
  EN 16931 CII XML embedded; validated against EN 16931 before they are issued.
- The French B2B flow (DGFiP schematron "BR-FR Flux 2" v1.3.0): electronic addresses BT-34 and BT-49
  of scheme 0225 from the SIREN (`FACTURX_SELLER_ELECTRONIC_ADDRESS`, `Customer::electronic_address`),
  the treatment note `BAR`, the billing framework BT-23, the mentions `AAB`, `PMD` and `PMT`, the
  invoice number format, the accepted VAT rates, the decimals of quantities and prices, the years,
  and a credit note's reference to the dated invoice it corrects. Invoices are in euros.
- An invoice paid in full (BT-23 `B2`/`S2`/`M2`) states its date of payment as due date and has no
  account to pay into.
- France and its overseas departments (`GP`, `MQ`, `GF`, `RE`, `YT`) are French for every rule.
- French mentions: nature of the operations and the date of the sale or service, early-payment
  discount, late penalties, recovery indemnity, VAT franchise (art. 293 B), reverse charge, VAT on
  debits.
- SIREN, SIRET, VAT number and IBAN checks; a French business customer must have a SIREN.
- Invoices, credit notes (381) and deposit invoices (386); a final invoice deducts its deposits.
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
