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
- `{inspection}`: the report, in French. Its first line concludes, such as `Conclusion : facture à
  refuser : 1 anomalie aux règles françaises.`, because the EN 16931 report that follows may accept
  an invoice the French rules refuse. An acceptable invoice says whether the official schematron
  ran: `FacturX::inspect` does not run it; to refuse uploads on the official rules, use
  `OfficialRules::inspect` (below).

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
checked. When a received invoice must meet every rule of the French flow, run the schematron too:
the feature `official-rules` does.

## The official rules (feature `official-rules`)

`OfficialRules` runs the schematron FR CTC that the FNFE-MPE publishes, version 1.4.0.04, with
[`einvoice-validator`](https://crates.io/crates/einvoice-validator): pure Rust, no Java. It reads
the invoice as `FacturX::inspect` does, then runs the official rules when the seller is established
in France; the findings land in `inspection.official`.

```toml
facturx-laravel-rust = { version = "0.3", features = ["official-rules"] }
# an application that only receives invoices needs no PDF rendering:
facturx-laravel-rust = { version = "0.3", default-features = false, features = ["official-rules"] }
```

The FNFE-MPE does not allow its rules to be redistributed, so they are downloaded once, from
fnfe-mpe.org, and checked against the SHA-256 that `einvoice-validator` pins:

```shell
laravel facturx:rules
```

They go to the cache of `einvoice-validator`: `EINVOICE_VALIDATOR_CACHE`, or the platform's cache
directory. On a server, run the command at deployment; nothing is downloaded afterwards.

```rust
use facturx_laravel_rust::{Official, OfficialRules};

let rules = OfficialRules::load()?; // once: the provider also registers it in the container
let inspection = rules.inspect(&bytes);
match &inspection.official {
    Some(Official::Ran(report)) => {
        for finding in &report.findings {
            println!("{finding}"); // [BR-FR-05_BT-22_PMD] bloquant : BR-FR-05/BT-22 : … (XPath)
        }
    }
    Some(Official::NotApplicable) => {} // a seller abroad: outside the French flow
    Some(Official::Failed(why)) => eprintln!("{why}"),
    None => {}
}
let accepted = inspection.is_acceptable(); // EN 16931, the FR-* rules and the official ones
```

- The rule set follows the document: for a Factur-X PDF, the one of its profile (EN 16931,
  EXTENDED or BASIC WL); for CII or UBL XML, and any other profile, the EN 16931 rules of the
  syntax, or EXTENDED-CTC-FR when it declares an extended profile.
- `is_acceptable()` is then false on a schema error or a fatal finding, and when the rules could
  not run on the document (`Official::Failed`). Warnings do not refuse it.
- `laravel facturx:check --official <file>` runs them too; it stops with `FX-RULES-MISSING` until
  `facturx:rules` has run, and with `FX-RULES-FEATURE` without the feature.
- Preparing a rule set takes about a quarter of a second, on its first use; checking an invoice
  then takes a few milliseconds. Load the rules once: inject `OfficialRules`, which the provider
  registers as a singleton.
- How far to trust them: the FNFE-MPE publishes its rules as XSLT compiled for Saxon. The CI runs
  them with Saxon-HE 12.10 and with `einvoice-validator` on the invoices of the conformance cases
  and on variants of them broken one French rule at a time, and requires the same findings from
  both, rule by rule and location by location (`.github/differential.py`).
- What they do not check: that the PDF itself is a valid PDF/A-3. Run veraPDF for that, when it
  matters to you.
- Licences: `einvoice-validator` is MIT and embeds the UBL 2.1 and UN/CEFACT CII D16B schemas, under
  their own terms (OASIS, UN/CEFACT, W3C); the downloaded rules stay under the FNFE-MPE's terms.

From the command line:

```shell
laravel facturx:check storage/inbox/facture.pdf
```

It prints the report, exits with an error when the invoice is refused (`FX-CHECK`) and reports an
unreadable path as `FX-CHECK-READ`.

For invoices uploaded through a form, do not use Laravel's `mimes` rule: it sniffs the content and
rejects XML.

A final invoice that cites several deposit invoices in BG-3 is read from its Factur-X or ZUGFeRD
PDF, against the Factur-X schema, which allows it. Known limit: the same XML received alone, as a
CII file, is read against the stricter CII D16B schema and refused with « duplicate
…/InvoiceReferencedDocument », though the official French rules accept it (with the feature
`official-rules`, `inspection.official` says so). Ask for the PDF, or check such an XML with
`OfficialRules`.

Runnable: `examples/receive.rs`.
