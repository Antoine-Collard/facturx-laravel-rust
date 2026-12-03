# Marketplaces and billing mandates

Three cases of XP Z12-014, annex A, that profile EN 16931 can carry. Each passes the FNFE-MPE
rules FR CTC 1.4.0.04 and Mustang in CI (cases `marketplace-paid`, `billing-mandate`,
`self-billed` and `self-billed-credit-note` of `examples/conformance.rs`).

## Sold on a marketplace that collected the payment (case 17a)

The marketplace collected the price from the buyer and pays you back. Your invoice is already
paid, and names the marketplace as payee (BG-10):

```rust
let invoice = Invoice::new(number, date, customer)
    .nature(Nature::Services)
    .line(Line::new("Prestation", dec!(1), dec!(1000), dec!(20)))
    .paid(dec!(1200))
    .due(paid_on) // the day it was paid, at the latest the invoice's date
    .payment(Payment::intermediary("Place Exemple SAS", Some("333333334")));
```

- The XML carries the payee's name and SIREN (BT-59, BT-61), the payment means `57` (the
  agreement between you and the marketplace), nothing left to pay, and the framework `S2` (an
  invoice already paid).
- The PDF says `Facture acquittée le 02/12/2026 via Place Exemple SAS`.
- An invoice not paid in full is refused (`FX-PAYMENT`).

The marketplace's own invoice of fees to you is an ordinary invoice it issues.

## Issued by a third party under a billing mandate (cases 19a, 17b)

A marketplace, a distributor or an accountant issues your invoices in your name, under a mandate
you gave it before the first one. Build the service with your company as seller, and say who
issues:

```rust
let facturx = FacturX::new(the_mandant_seller, settings);
let invoice = invoice.issued_by("Place Exemple SAS");
```

- The invoice says `Facture établie par Place Exemple SAS au nom et pour le compte de <vendeur>`,
  printed and as a note of subject `DCL`, where annex A puts it.
- Its number follows a series of its own for each seller it issues for (BOI-TVA-DECLA-30-20-20-10,
  § 120-130). `FacturX::next_number` keeps one series per prefix and year: give the service of
  each seller its own prefixes, `Settings { prefixes: Prefixes { invoice: "MP-ACME".into(), .. }, .. }`.
- The seller accepts each invoice, and receives its life-cycle statuses at its electronic address
  (`FACTURX_SELLER_ELECTRONIC_ADDRESS`, such as `SIREN_MANDAT`).

The third party as a structured *tiers facturant* exists only in the EXTENDED-CTC-FR profile, which
the package does not produce.

## Self-billing (cases 19b, 23)

Your company buys, and issues the invoice in its supplier's name under a billing mandate. The
service's seller is then the supplier, and the customer your company:

```rust
let facturx = FacturX::new(supplier_as_seller, settings);
let invoice = Invoice::new(number, date, your_company_as_customer)
    .nature(Nature::Goods)
    .line(Line::new("Lait, collecte de décembre", dec!(1000), dec!(0.5), dec!(5.5)))
    .self_billed();
```

- The document takes the self-billed type: 389 for an invoice, 261 for a credit note, 500 for a
  deposit invoice. A credit note on a deposit has no self-billed type and is refused
  (`FX-SELF-BILLED`).
- It says `Autofacturation : facture établie par <client> au nom et pour le compte de <vendeur>`
  (CGI, ann. II, art. 242 nonies A, I-14°), printed and as a note `DCL`.
- It goes to the supplier at its electronic address, which starts with the supplier's SIREN
  (BR-FR-22): the supplier's `electronic_address` on the `Seller`, or its SIREN.
- Number them in a series per supplier: the service of each supplier with prefixes of its own, as
  above, such as `AF-ACME`.
- The supplier accepts each invoice and keeps the duplicate; its statuses (approved, refused,
  collected) come back to you.

Both companies must be established in France with a SIREN; an individual selling to you is a
supplier like any other once it has a SIREN. An individual without one, such as the owner of
solar panels of 3 kWc at most, is outside e-invoicing.

## Not covered

Several payees, a factor, a payer other than the buyer, a multi-vendor invoice (`B8`, `S8`,
`M8`) and netting self-billing (`B9`, `S9`, `M9`) need EXTENDED-CTC-FR.
