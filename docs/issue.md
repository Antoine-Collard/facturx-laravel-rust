# Issue an invoice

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
        .nature(Nature::Services)
        .line(Line::new("Accompagnement stratégique", dec!(3), dec!(450), dec!(20)).unit("DAY"))
        .line(Line::new("Synthèse écrite", dec!(1), dec!(300), dec!(20)));

    facturx.pdf(&invoice).await
}
```

A runnable version without an application: `examples/issue.rs`.

## What each call does

- `facturx.prepare(&invoice)?` runs every French and EN 16931 check once and returns a `Prepared`:
  `invoice()` (the EN 16931 model, with totals), `xml()`, `embed(&pdf_a3)`, `view()`, `proof()`.
- `facturx.xml(&invoice)?` the CII XML alone, as a `String`.
- `facturx.pdf(&invoice).await?` the Factur-X PDF (feature `pdf`), as an `InvoicePdf`: `bytes()`,
  `into_bytes()`, `filename()`, `number()`. Returned from a handler it opens in the browser.
- `facturx.embed(&pdf_a3, &invoice)?` embeds the invoice into any PDF/A-3 you rendered yourself. A PDF
  that is not PDF/A-3, is encrypted or already carries an invoice is refused with `Error::Embed`.
- `facturx.pdf_with(&typst, &invoice)` renders with your own `facturx_laravel_rust::Typst`
  (`Typst::new(directory)`, or `Typst::fake()` in tests); the configured
  template must exist in its root, the bundled one is not a fallback there.

`Prepared` is what an invoice becomes once every check passed: `invoice()` is the EN 16931 model,
`proof()` the `Validated` proof other `en16931` functions ask for, `view()` the data the PDF is
rendered from, `xml()` the CII and `embed(&pdf_a3)` the embedding into a PDF/A-3.

`prepare`, `xml` and `embed` return `facturx_laravel_rust::Error`; `pdf`, `archive` and `mail` return
`laravel::Result`, into which it converts, so `?` works in a handler. An invoice that fails a check
is never produced. `Error::SellerNotConfigured` lists the missing seller variables, `Error::Template`
reports an unknown template, `Error::Input` a value that cannot be represented, `Error::French` and
`Error::En16931` a refused invoice, and `Error::Embed` a PDF that cannot carry the invoice.

## Building the invoice

- `Invoice::new(number, date, customer)`, then `.line(Line::new(description, quantity, unit_price, vat_rate))`.
  `vat_rate` is a percentage: `20` for 20 %, `5.5` for 5,5 %.
- `Line::unit("DAY")` sets the unit code; `Line::discount(..)` see `discounts.md`.
- `.nature(..)` is mandatory (`FX-NATURE` without it): `Nature::Goods` for deliveries of goods only,
  `Nature::Services` for services only, `Nature::Mixed` for goods and services that are independent
  operations. A good that only goes with a service, such as a part fitted during a repair, follows
  the service. It is printed as the nature of the operations and sets the first letter of the
  billing framework (BT-23: `B`, `S` or `M`), which decides when the VAT is due.
- `.early_payment_discount(text)` states the early-payment discount granted on this invoice
  (`FACTURX_EARLY_PAYMENT_DISCOUNT` otherwise, `néant` by default).
- `.due(date)` sets the due date; otherwise `FACTURX_PAYMENT_DAYS` after the invoice date.
- `.purchase_order("BC-7781")`, `.buyer_reference("REF-ACME")`, `.note(text)`,
  `.delivered_to(address)`. Invoices are in euros unless `.currency("USD").exchange_rate(rate)`
  says otherwise (see `vat-regimes.md`).
- `.coded_note(subject, text)` adds a note with its UNTDID 4451 subject code, printed and carried in
  the XML: `PAI` when a third party pays part of the invoice, `ABU` for a contractual reserve
  clause, a retention of payment (XP Z12-014, annex A, cases 4 and 26). One note per code.
- A French business customer cannot be given more than the legal payment term: 60 days after the
  invoice, or 45 days end of month, reckoned either way (`FX-DUE-DATE-LIMIT`). When a sector
  derogation allows longer (Code de commerce, art. L441-11: toys, sports articles, farm
  machinery…) and the contract states it, `.derogatory_payment_term()` lifts the check.
- `.delivered_on(date)` is the date of the sale or of the service, a mandatory mention (BT-72),
  printed as `Livraison`, `Prestation` or `Livraison / prestation` by the nature. Without it the
  invoice date is used, which is right only when the sale or service took place that day; a credit
  note uses the date of the invoice it corrects. On a deposit invoice it is the date the deposit
  was paid, printed `Acompte versé le`: the payment date of a deposit invoice paid in full, and
  none while it is unpaid. The delivery address (`.delivered_to(..)`) is yours to give when it
  differs from the billing address.
- `.paid(amount)` states an amount already paid (VAT included), deducted from what is due, and
  carried in a `PAI` note. Never use it for a deposit invoice: take deposits back with
  `.deducts_deposit(..)` (`credit-notes-and-deposits.md`), or the final invoice declares the
  deposit's VAT a second time. A credit note takes no payment (`FX-KIND`).
  When the payment covers the whole invoice, the invoice is *acquittée*: no account to pay into,
  and `.due(date)`, required then, is the date it was paid, printed `Payée le`. It may precede the
  invoice but not follow it (`FX-PAID-DATE`). An invoice paid when issued is in the billing
  framework `B2`, `S2` or `M2`, whose due date BT-9 is that payment date; a final invoice after
  deposits stays in `B4`, `S4` or `M4`, whose BT-9 is the invoice date (BR-FR-CO-07), while the
  PDF and the payment terms still give the payment date. When VAT is due on payment (services
  without the option for debits), the seller also owes its platform a « Encaissée » status, which
  this package does not send. A document with nothing to pay and no payment (a total of zero, or
  deposits that cover everything) says « Aucun montant à régler ».
- A balance in the customer's favour (deposits or payments above the total) is refused: issue a
  credit note for it.
- Customers: `Customer::business(name, siren, address)` (a French business customer must have a valid
  SIREN; it is reached through the e-invoicing directory), `Customer::foreign_business(name,
  address)` (no SIREN, give its VAT number) and
  `Customer::person(name, address)` (no SIREN; the 40 € recovery indemnity is replaced by a note
  that it does not apply, and the late penalties of the Code de commerce by the interest at the
  legal rate after formal notice, code civil art. 1231-6). A customer outside the directory — a
  private person, a business abroad, in French Guiana or in Mayotte — needs `.email(..)`: the
  invoice carries it as the customer's electronic address, mandatory in the French flow (BT-49,
  BR-FR-12; `FX-CUSTOMER-EMAIL`). An address in France needs a street, a post code and a city;
  abroad, a city.
- `facturx_laravel_rust::today()` is today's date in Paris, by the application's clock.
- Identifiers are checked before anything is issued: SIREN and SIRET check digits (La Poste included),
  and French VAT numbers whose key and SIREN match. A French business customer must have a valid
  SIREN, as the e-invoicing reform requires; the seller VAT number is required on an invoice that
  charges VAT, and on a reverse charge, an intra-community supply or an export.

For the French B2B flow the XML also carries, without anything to set: the electronic addresses
of seller and customer (BT-34, BT-49, scheme 0225, the SIRENs unless
`FACTURX_SELLER_ELECTRONIC_ADDRESS` or `Customer::electronic_address(..)` give the address listed in
the e-invoicing directory), the treatment note `BAR` (`B2B`, `B2BINT` for a business abroad, `B2C`
for a private person) and the billing framework BT-23 (`S1` for services, `B4` for goods after a
deposit, `M2` for a mixed invoice already paid…). An invoice to a private person is outside that
flow: its electronic address is the customer's e-mail, and the recovery indemnity does not apply to
it.

An invoice is refused when it has no line, a VAT rate outside 0 to 100, a due date before the invoice
date (unless it is paid in full), an amount paid or a deposit that is zero or negative, a deposit
taken back above what the invoice charges at its rate, or an amount paid above the total.

A `Date` is built with `Date::new(2026, 12, 2)?`. The crate re-exports `en16931`, `en16931_formats`,
`Date` and `Decimal`.

## Totals

```rust
let prepared = facturx.prepare(&invoice)?;
let totals = &prepared.invoice().totals;
let (net, gross, due) = (
    totals.taxable_total.into_decimal(),
    totals.gross_total.into_decimal(),
    totals.due.into_decimal(),
);
let vat = totals.vat_total.map(|vat| vat.into_decimal()); // None when no VAT is charged
```

## From a web handler

A refused invoice answers **422** with `?`: `Error::French`, `Error::En16931` and `Error::Input`
carry that status. An unconfigured seller, a missing template or a PDF that cannot carry the invoice
stay 500. A client sending `Accept: application/json` gets the message with the rule codes, even with
`APP_DEBUG=false`.

`Invoice` deserializes from JSON, so a form or an API payload maps onto it directly; amounts are
accepted as strings or numbers, and an unknown field, such as `deposit` for `deposits`, does not
deserialize. `Invoice`, `Customer` and `Decimal` are not Laravel input types, so `request.json()` and
`#[laravel::input]` cannot hold them (take amounts as `String` if you want a validated DTO); parse the
body yourself and map the error to `Error::Input`:

```rust
use laravel::http::Request;
use laravel::prelude::*;
use facturx_laravel_rust::{Error, FacturX, Invoice};

async fn issue(facturx: Inject<FacturX>, request: Request) -> laravel::Result<String> {
    let body = request.content().or_abort(400)?;
    let invoice: Invoice =
        serde_json::from_slice(body).map_err(|error| Error::Input(error.to_string()))?;
    facturx.prepare(&invoice)?;
    Ok(invoice.number)
}
```

A body that fits it:

```json
{
  "number": "F-2026-00042",
  "issue_date": "2026-12-02",
  "customer": {
    "name": "Globex SAS", "business": true, "siren": "222222226",
    "address": { "street": "5 avenue des Tilleuls", "post_code": "75011", "city": "Paris" }
  },
  "lines": [{ "description": "Conseil", "quantity": "2", "unit_price": "450.00", "vat_rate": "20" }]
}
```

## Errors

Every error starts with a stable code and ends with an `À faire :` line; `Error::code()` returns the
`FX-` code. Every code is in `errors.md`.

## Layout

`laravel facturx:template` copies the Typst template to `resources/pdf/facturx/invoice.typ`; from then
on that copy is rendered. It never overwrites an existing file (`FX-TEMPLATE-EXISTS`). With
`FACTURX_TEMPLATE=invoices.facture` it goes to `resources/pdf/invoices/facture.typ` instead, and only a
template other than the default must exist before the first invoice.

The template reads `data.cbor`, which holds the
[`View`](https://docs.rs/facturx-laravel-rust/latest/facturx_laravel_rust/view/struct.View.html) of the invoice.
Every value is already formatted the French way (`1 751,88 €`, `02/12/2026`), so the template only lays
things out and cannot disagree with the XML. A test pins the keys of `View`: what a published template
reads is not renamed without notice.
