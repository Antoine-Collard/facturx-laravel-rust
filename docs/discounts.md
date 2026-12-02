# Discounts

On a line:

```rust
Line::new("Accompagnement stratégique", dec!(3), dec!(450), dec!(20))
    .discount(Discount::percent(dec!(10)).reason("Remise fidélité"))
```

On the whole invoice, split per VAT rate:

```rust
invoice.discount(Discount::percent(dec!(5)).reason("Remise partenaire"))
```

`Discount::amount(value)` is a fixed amount excluding VAT.

Rules:

- A discount has a percentage or an amount, never both and never neither (`FX-DISCOUNT-SHAPE`).
- Discounts on the whole invoice apply in the order they are added, each on the base the previous
  ones left. One that is negative, or that would take a rate below zero, is refused
  (`FX-DISCOUNT-RANGE`).
- A fixed `Discount::amount` on the whole invoice needs a single VAT rate; with several rates it is
  refused (`FX-DISCOUNT-MULTI-RATE`): use `Discount::percent`, or apply it to a line.
- Every discount is printed with its reason and carried in the XML as an allowance (UNTDID 5189
  code `95`); a blank reason prints `Remise`.
- A discount lowers the price and the VAT base now. An early-payment discount (*escompte*) is not a
  discount: it is only granted if the customer pays early, so the invoice states its conditions
  instead, with `.early_payment_discount(text)` or `FACTURX_EARLY_PAYMENT_DISCOUNT` (note AAB). If
  the text adds that "la taxe déductible est limitée au prix effectivement payé", no credit note is
  needed when the customer takes it (XP Z12-014, annex A, case 22a).
- Discounts on the whole invoice do not apply to deposits taken back (`credit-notes-and-deposits.md`).

Runnable: `examples/discounts.rs`.
