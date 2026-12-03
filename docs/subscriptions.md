# Subscriptions and means of payment

What a subscription business invoices: the period a payment covers, the contract it is due under,
and payment by SEPA direct debit or bank card. Every example below is checked in CI against
Mustang and the FNFE-MPE schematron FR CTC 1.4.0.04 (cases `subscription-direct-debit` and
`subscription-card-paid` of `examples/conformance.rs`).

## Period and contract

```rust
let invoice = Invoice::new(number, date, customer)
    .nature(Nature::Services)
    .line(Line::new("Abonnement Pro, décembre", dec!(1), dec!(49), dec!(20)))
    .contract("ABO-0007")                                  // BT-12
    .period(Date::new(2026, 12, 1)?, Date::new(2026, 12, 31)?); // BG-14, both days included
```

- The period is carried as BG-14 (BT-73, BT-74) and printed `Période : du 01/12/2026 au
  31/12/2026`. It stands for the date of the service on the PDF, unless you also give
  `.delivered_on(date)`. A period that ends before it starts is refused (`FX-PERIOD`); its years
  follow `FR-DATE`, as every date of the invoice.
- The contract is carried as BT-12 and printed `Contrat : ABO-0007`.

## SEPA direct debit

Set the seller's SEPA creditor identifier (ICS), as the bank assigned it:

```dotenv
FACTURX_SEPA_CREDITOR_ID=FR72ZZZ123456
```

Then give the mandate the customer signed and the account it names:

```rust
let invoice = invoice.payment(Payment::direct_debit("MANDAT-0007", "FR7630004000031234567890143"));
```

- The XML carries the payment means code `59`, the mandate (BT-89), the creditor identifier
  (BT-90) and the account debited (BT-91).
- The PDF states the debit date, `Prélèvement SEPA le 01/01/2027`, then the account masked
  (`···· 0143`), the mandate and the creditor identifier: the invoice serves as the
  pre-notification the debit owes the customer.
- Refused: no creditor identifier (`FX-CREDITOR-ID`), a blank mandate (`FX-MANDATE`), an invalid
  account (`FX-DEBTOR-IBAN`), and a direct debit on an invoice with nothing left to pay
  (`FX-PAYMENT`). The application refuses to boot on a creditor identifier whose check is wrong
  (`FX-BOOT-CREDITOR-ID`).

## Bank card

A subscription charged at checkout is paid in full when it is invoiced:

```rust
let invoice = invoice
    .paid(dec!(58.80))                         // the total, VAT included
    .due(paid_on)                              // the day it was charged
    .payment(Payment::card_ending("4242"));    // the last four digits, never the full number
```

- The XML carries the payment means code `48` and, when given, the last four digits (BT-87).
- The PDF states `Facture acquittée le …` and `Payée par carte bancaire ···· 4242`; an invoice
  still to be charged states `Paiement par carte bancaire`.
- More than the last four digits is refused (`FX-CARD`).

## Transfer

Without `.payment(..)`, the customer pays by SEPA transfer to `FACTURX_IBAN`, as before;
`Payment::Transfer` says so explicitly, and is refused without `FACTURX_IBAN` (`FX-PAYMENT`).

A credit note is not paid by the customer: it takes no `.payment(..)` (`FX-KIND`).

## In JSON

```json
{
  "contract": "ABO-0007",
  "period": { "start": "2026-12-01", "end": "2026-12-31" },
  "payment": { "method": "direct_debit", "mandate": "MANDAT-0007", "debtor_iban": "FR7630004000031234567890143" }
}
```

`payment` is `{ "method": "transfer" }`, `{ "method": "card", "last_digits": "4242" }` or the
direct debit above.
