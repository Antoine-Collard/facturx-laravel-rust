# Credit notes (avoirs) and deposit invoices (acomptes)

## Credit note

`Invoice::credit_note(number, date, customer, corrected_number, corrected_date)` issues an *avoir*
(type 381) that names the invoice it corrects and its date, both required by the French flow
(BR-FR-CO-05; `FR-CREDIT-NOTE` when the date is missing from JSON). Amounts are positive: the
document type says the amount is owed to the customer. It carries no due date and no account to pay
into, and no payment (`FX-KIND`), but keeps the discount, penalty and indemnity mentions (AAB, PMD, PMT), which BR-FR-05
wants on every document.

```rust
let credit_note = Invoice::credit_note(
    "A-2026-00001",
    Date::new(2026, 12, 10)?,
    customer,
    "F-2026-00042",   // the invoice it corrects
    issue_date,       // and its date
)
.nature(Nature::Services)
.line(Line::new("Remise commerciale", dec!(1), dec!(100), dec!(20)));
```

Number it with `facturx.next_number(Kind::CreditNote, date)` (prefix `FACTURX_CREDIT_NOTE_PREFIX`,
`A` by default). To correct an invoice that was archived, issue a credit note and then a new invoice
under a new number: `archive` refuses to write over an archived invoice (`FX-ARCHIVE-EXISTS`).

A credit note on a deposit invoice is `Invoice::deposit_credit_note(..)`, with the same arguments,
titled « Avoir sur acompte »: type 503, which the customer books against the deposit rather than as a credit note on a sale (XP
Z12-014, annex A, case 20). It is numbered in the credit-note series
(`Kind::DepositCreditNote`).

Runnable: `examples/credit_note.rs`.

## Deposit invoice

`Invoice::deposit(number, date, customer)` issues a *facture d'acompte* (type 386), numbered with
`Kind::Deposit` (prefix `FA`).

The final invoice lists everything sold, then takes the deposit back with
`.deducts_deposit(number, date, net_amount, vat_rate)`: the amount the deposit invoice charged before
VAT, at its rate. Call it once per VAT rate of the deposit invoice.

The deposit comes back as a line of quantity −1 (« Reprise de l'acompte FA-2026-00001 du
15/11/2026 »). The final invoice then states only the VAT still owed, which is the VAT the
administration pre-fills the seller's return with: the VAT of the deposit was already declared from
the deposit invoice. This is the first option of the French standard XP Z12-014 (annex A, cases 20
and 21). Its other option, deducting the deposit as an amount already paid (BT-113), declares the
deposit's VAT a second time: never use `.paid(..)` for a deposit. The final invoice carries the
billing framework `B4`, `S4` or `M4` and names the deposit invoice with its date (BG-3).

With several deposit invoices, the standard wants every one in BG-3, and the Factur-X schema allows
it. `en16931-formats` 0.11 writes only the first there, so this version names every deposit invoice
on its own line and in a note (« Factures d'acompte reprises : … »). The amounts and the VAT are
right either way. A fix for `en16931-formats` is proposed upstream; once it is released, every
deposit invoice goes in BG-3.

A deposit of 500 € excluding VAT at 20 %, on a mission of 1 500 € excluding VAT: the final invoice
charges 1 000 € excluding VAT and 200 € of VAT, and asks for 1 200 €.

```rust
let deposit = Invoice::deposit("FA-2026-00001", deposit_date, customer.clone())
    .nature(Nature::Services)
    .line(Line::new("Acompte de 30 % sur la mission", dec!(1), dec!(500), dec!(20)));

let invoice = Invoice::new("F-2026-00042", date, customer)
    .nature(Nature::Services)
    .line(Line::new("Mission de conseil", dec!(1), dec!(1500), dec!(20)))
    .deducts_deposit("FA-2026-00001", deposit_date, dec!(500), dec!(20));
```

Discounts on the whole invoice apply to what is sold, not to the deposit taken back. A deposit of
zero or less is refused (`FX-DEPOSIT-AMOUNT`), and so are deposits above what the invoice charges at
their rate (`FX-DEPOSIT-EXCEEDS`) and deposits on any document but a final invoice
(`FX-DEPOSIT-KIND`).

A deposit invoice issued once the deposit is paid takes `.paid(total)` and `.due(payment_date)`:
its VAT is due on payment, goods and services alike, so it never carries the VAT-on-debits code.

In JSON: `"deposits": [{ "number": "FA-2026-00001", "date": "2026-11-15", "net_amount": "500",
"vat_rate": "20" }]`.

Runnable: `examples/deposit.rs`.
