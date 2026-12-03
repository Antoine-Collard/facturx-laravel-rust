# Validate a received invoice

`FacturX::inspect(&bytes)` reads a Factur-X or ZUGFeRD PDF, a CII XML or a UBL XML, and checks it
against EN 16931 and the French rules. It needs no application and no seller.

```rust
use facturx_laravel_rust::FacturX;

let inspection = FacturX::inspect(&bytes);
println!("{inspection}"); // the EN 16931 report, then the French findings with their codes

match inspection.into_result() {
    Ok(invoice) => { /* an acceptable en16931::Invoice */ }
    Err(inspection) => eprintln!("{inspection}"),
}
```

- `is_acceptable()`: EN 16931 accepts it and no French rule is broken.
- `invoice()`: the invoice that was read, even when it is not acceptable.
- `french`: the French findings, each with its `FR-` code (see `errors.md`).

The French rules checked on a received invoice whose seller is French: valid seller SIREN and SIRET,
seller VAT number (on an invoice that charges VAT, a reverse charge, an intra-community supply or an
export), the invoice number format, the VAT rates, the decimals of quantities and prices, the
years of the dates, euros, the length of the electronic addresses, and `FR-DUE-DATE`: a due date or payment
terms. `FR-DUE-DATE` can only fire on received invoices; an invoice you issue always gets a due
date. Whatever the seller: the buyer SIREN and VAT number key of a French business buyer, the
electronic addresses (scheme 0225) of a B2B invoice, and an invoice under the franchise charging no
VAT.

These are the `FR-*` rules of this crate, not the full "BR-FR" schematron of the French flow
(FNFE-MPE, XP Z12-012; v1.4.0.04 in force since October 2026): the treatment note
`BAR`, the billing framework BT-23 or the notes `AAB`, `PMD` and `PMT` of a received invoice are not
checked. When a received invoice must meet every rule of the French flow, run the schematron on it
too, with [Mustang](https://github.com/ZUGFeRD/mustangproject) for instance.

From the command line:

```shell
laravel facturx:check storage/inbox/facture.pdf
```

It prints the report, exits with an error when the invoice is refused (`FX-CHECK`) and reports an
unreadable path as `FX-CHECK-READ`.

For invoices uploaded through a form, do not use Laravel's `mimes` rule: it sniffs the content and
rejects XML.

Known limit: a final invoice that cites several deposit invoices in BG-3 is valid Factur-X, but
`en16931-formats` 0.11 reads it against the stricter D16B schema and refuses it with « duplicate
…/InvoiceReferencedDocument ». The fix is proposed upstream; until it is released, check such an
invoice by hand.

Runnable: `examples/receive.rs`.
