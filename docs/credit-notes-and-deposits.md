# Credit notes (avoirs) and deposit invoices (acomptes)

## Credit note

`Invoice::credit_note(number, date, customer, corrected_number, corrected_date)` issues an *avoir*
(type 381) that names the invoice it corrects and its date, both required by the French flow
(BR-FR-CO-05; `FR-CREDIT-NOTE` when the date is missing from JSON). Amounts are positive: the
document type says the amount is owed to the customer. It carries no due date and no account to pay
into, but keeps the discount and penalty mentions (AAB, PMD, and PMT for a business), which BR-FR-05
wants on every document.

```rust
let credit_note = Invoice::credit_note(
    "A-2026-00001",
    Date::new(2026, 12, 10)?,
    customer,
    "F-2026-00042",   // the invoice it corrects
    issue_date,       // and its date
)
.line(Line::new("Remise commerciale", dec!(1), dec!(100), dec!(20)));
```

Number it with `facturx.next_number(Kind::CreditNote, date)` (prefix `FACTURX_CREDIT_NOTE_PREFIX`,
`A` by default). To correct an invoice that was archived, issue a credit note and then a new invoice
under a new number: `archive` refuses to write over an archived invoice (`FX-ARCHIVE-EXISTS`).

Runnable: `examples/credit_note.rs`.

## Deposit invoice

`Invoice::deposit(number, date, customer)` issues a *facture d'acompte* (type 386), numbered with
`Kind::Deposit` (prefix `FA`).

The final invoice deducts it with `.deducts_deposit(number, Some(date), amount)`, names it, and asks
only for the rest. The amount is what was paid, VAT included: a deposit of 500 € excluding VAT at
20 % is 600 €, and a final invoice of 1 500 € excluding VAT (1 800 €) asks for 1 200.

```rust
let deposit = Invoice::deposit("FA-2026-00001", deposit_date, customer.clone())
    .line(Line::new("Acompte de 30 % sur la mission", dec!(1), dec!(500), dec!(20)));

let invoice = Invoice::new("F-2026-00042", date, customer)
    .line(Line::new("Mission de conseil", dec!(1), dec!(1500), dec!(20)))
    .deducts_deposit("FA-2026-00001", Some(deposit_date), dec!(600));
```

A deposit amount that is zero or negative is refused (`FX-DEPOSIT-AMOUNT`), and so is a total of
deposits and payments above the invoice total (`FX-PAID-EXCEEDS`).

Runnable: `examples/deposit.rs`.
