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

The French rules checked on a received invoice from a French seller: valid seller SIREN and SIRET,
seller VAT number (on an invoice that charges VAT, a reverse charge, an intra-community supply or an
export), buyer SIREN for a French business, buyer VAT number key, an invoice under the
franchise charging no VAT, and `FR-DUE-DATE`: a due date or payment terms. `FR-DUE-DATE` can only
fire on received invoices; an invoice you issue always gets a due date.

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
