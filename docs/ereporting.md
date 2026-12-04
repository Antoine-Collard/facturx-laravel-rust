# E-reporting (flux 10)

What e-invoicing does not carry, the administration receives as e-reporting, through your
*plateforme agréée*, on the same calendar as e-invoicing (large companies and ETI from
1 September 2026, the others from 1 September 2027):

- sales to private persons (B2C), summed per day;
- sales to businesses not established in France, and purchases from them, invoice by invoice;
- the payments collected for those sales when VAT is due on payment (services, deposits).

The format is the DGFiP's (external specifications v3.2, annexes 6 and 7). Every file the
package writes passes the FNFE-MPE rule set `fr-ctc-flux10` 1.4.0.04 and the DGFiP's XSD; CI
checks the files of `examples/reporting.rs`.

A file is one of two reports, each for a period your VAT regime sets (ten days, a month, two
months: ask your platform):

| Report | Blocks | What |
|---|---|---|
| `TransactionsReport` | 10.1, 10.3 | international invoices; B2C sales per day, currency and category |
| `PaymentsReport` | 10.2, 10.4 | payments of international invoices; B2C payments per day and rate |

## Before you write one

- **Ask your platform first.** Many platforms build the e-reporting themselves from the invoices
  and the payment data you send them, or from a CSV of your till. Write the files with this
  package when your platform takes them ready-made (syntax `FRR`), or when you want to check what
  it will declare.
- **Payments are owed only where VAT is due on payment**: services (without the option for VAT
  on debits) and deposits. A shop that sells goods reports its B2C sales, but no payments.
- **What goes where**: a sale to a private person is B2C (10.3); a sale to a business established
  abroad, in French Guiana or in Mayotte is international (10.1); a sale to a business established
  in France is neither, it is an e-invoice. `TransactionsReport::invoice` sorts them for you and
  refuses the last kind (`FX-REPORT-SCOPE`).

## Transactions

```rust
use facturx_laravel_rust::ereporting::{Declarant, Sender, TransactionsReport};

let mut report = TransactionsReport::new(
    Declarant::seller("123456782", "Exemple SAS"),
    Sender::new("0042", "Ma Plateforme"),          // FACTURX_PLATFORM_ID and its name
    Date::new(2026, 12, 1)?,
    Date::new(2026, 12, 10)?,
);
for invoice in invoices_of_the_period {
    report.invoice(facturx.prepare(&invoice)?.invoice())?;
}
let xml = report.xml()?;
platform.send(&Document::with_syntax("ereporting.xml", Syntax::Frr, xml)).await?;
```

`invoice` sorts each document:

- to a private person: its lines go to the day it was issued, in its currency, as goods (`TLB1`)
  or services (`TPS1`) after its billing framework, one subtotal per rate. Lines not subject to
  VAT in France (export, intra-EU, exempt, franchise) go to `TNT1` at 0 %. A credit note counts
  negative. A mixed sale needs `mixed_sale(&invoice, |line| Nature::Goods or Services)`;
- to or from a business established abroad, in French Guiana or in Mayotte: block 10.1, with its
  parties (SIREN in France, VAT number in the EU, country and name elsewhere), totals, VAT in euros
  and breakdown;
- between two businesses established where e-invoicing applies: refused (`FX-REPORT-SCOPE`), it
  goes to the platform as an invoice.

Sales recorded elsewhere, such as a till's daily Z ticket, go in by their totals:

```rust
report.day_total(date, "EUR", Category::Goods, dec!(20), taxable, vat)?;
report.day_total(date, "EUR", Category::Margin, dec!(20), margin, vat_on_margin)?; // TMA1
report.day_count(date, "EUR", Category::Goods, 57)?; // the 57 sales of the ticket
```

`day_count` says how many sales a day's totals gather (`TransactionsCount`), once per day,
currency and category, whatever the rates; an invoice added the same day counts one more.

A purchase from a supplier abroad is reported by its buyer: `Declarant::buyer(siren, name)`, then
`invoice(&received)` with the invoice as `FacturX::inspect` reads it.

## Payments

```rust
let mut payments = PaymentsReport::new(declarant, sender, start, end);
payments.sale_paid(prepared.invoice(), paid_on)?;          // a B2C sale, all its rates
payments.day_payments(date, &[(dec!(20), dec!(96))])?;     // B2C takings of a day, VAT included
payments.invoice_payment("F-2026-00099", issued, paid_on, &[(dec!(20), dec!(1200))])?;
payments.invoice_paid(prepared.invoice(), paid_on)?;       // an international invoice in full
```

Amounts are in euros, VAT included, per rate; a payment is positive. Only payments of services
with VAT due on payment are reported: not under VAT on debits, not when the buyer self-assesses
the VAT.

## Correct

`.corrective()` replaces everything reported for the period: the report must then hold all of it
again. Its id gets `-RE-` and the time it is made, since every report of a period needs its own.

## The header

- The id is `TRX-<SIREN>-<start>-<end>` or `PAY-…`, or yours with `.id(..)`: 50 characters at
  most, letters, digits, space and `+ _ / -`.
- `.created_at(date, seconds)` sets when it is made; now, by default. A report is made after its
  period ends.
- The sender is the platform: its four-character registration number.

## Not covered

The rules leave some cases open; the package follows the reading below, and you can always use
`day_total`:

- a B2C credit note is netted, negative, in the day it is issued;
- sales under the VAT franchise go to `TNT1`;
- payments are reported per payment, never netted with refunds (correct the period instead).

## Errors

`FX-REPORT-SCOPE`, `FX-REPORT-MIXED`, `FX-REPORT-PERIOD`, `FX-REPORT-RATE`, `FX-REPORT-AMOUNT`,
`FX-REPORT-ID`, `FX-REPORT-PLATFORM`, `FX-REPORT-SIREN`, `FX-REPORT-EMPTY`: see `errors.md`.
