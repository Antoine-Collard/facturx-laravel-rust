# VAT regimes

## Franchise en base (art. 293 B du CGI)

Set `FACTURX_VAT_FRANCHISE=true` (or `Settings { vat_franchise: true, .. }`). The seller then needs no
VAT number, every line must be at 0 %, and the mention "TVA non applicable, art. 293 B du code général des impôts" is
printed for you. A line with a rate is refused rather than silently untaxed
(`FX-VAT-FRANCHISE-RATE`). An invoice that charges VAT requires the seller VAT number
(`FR-SELLER-VAT`); a seller without one gives its SIREN as tax registration (BT-32).

## Lines at 0 % outside the franchise

A 0 % line needs a reason, carried by one invoice-level exemption (`FX-VAT-NO-EXEMPTION` otherwise):

```rust
.exemption(Exemption::reverse_charge())      // autoliquidation, category AE
.exemption(Exemption::intra_community())     // livraison intracommunautaire, category K
.exemption(Exemption::export())              // export outside the EU, category G
.exemption(Exemption::new("E", "your mention").code("a VATEX code"))  // any other case
```

- The category is `E`, `AE`, `K`, `G` or `O`, in any case; any other is refused
  (`FX-EXEMPTION-CATEGORY`). A line in category `O` states no rate.
- An intra-community supply also states where and when the goods were delivered:
  `.delivered_to(address).delivered_on(date)`.
- An invoice carries one exemption: an order mixing several is split into two invoices.
- For the reverse charge the exemption code is `VATEX-FR-AE`.

## VAT on debits

`FACTURX_VAT_ON_DEBITS=true` prints the VAT-on-debits option.

## Foreign business customer

It has no SIREN: build it with `Customer::foreign_business` and give its VAT number.

```rust
let customer = Customer::foreign_business(
    "Muster GmbH",
    Address::new("Friedrichstraße 10", "10117", "Berlin").in_country("DE"),
)
.vat_number("DE123456789");
let invoice = Invoice::new("F-2026-00048", date, customer)
    .line(Line::new("Conseil", dec!(2), dec!(450), dec!(0)))
    .exemption(Exemption::reverse_charge());
```

A French business customer must have a valid SIREN (`FR-BUYER-SIREN`) and, when it gives a French VAT
number, one whose key and SIREN match (`FR-BUYER-VAT`). A business in Guadeloupe, Martinique, French
Guiana, Réunion or Mayotte (country `GP`, `MQ`, `GF`, `RE`, `YT`) is a French business.

Invoices are in euros: another currency is refused (`FR-CURRENCY`), since the French flow then wants
the VAT total converted to euros, which this package does not compute.

Runnable: `examples/vat_regimes.rs`.
