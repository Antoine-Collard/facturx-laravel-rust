# VAT regimes

## Franchise en base (art. 293 B du CGI)

Set `FACTURX_VAT_FRANCHISE=true` (or `Settings { vat_franchise: true, .. }`). The seller then needs no
VAT number, every line must be at 0 %, and the mention "TVA non applicable, art. 293 B du code
général des impôts" is printed for you. A line with a rate is refused rather than silently untaxed
(`FX-VAT-FRANCHISE-RATE`), and so is an exemption, which the franchise replaces
(`FX-EXEMPTION-UNUSED`). A seller without a VAT number gives its SIREN as tax registration (BT-32).

On 1 January 2027 VAT moves from the CGI to the code des impositions sur les biens et services
(CIBS, ordonnance n° 2026-671): the franchise is defined by article L. 233-3, and article L. 213-12
exempts intra-European supplies of goods (1°) and exports of goods (2°). The built-in mentions follow
the invoice date: an invoice dated before 2027 cites the CGI, one dated from 1 January 2027 cites the
CIBS — « TVA non applicable, art. L. 233-3 du code des impositions sur les biens et services »,
« Exonération de TVA, article L. 213-12, 1° (or 2°) du code des impositions sur les biens et
services ». The CGI references stay admitted until 31 December 2027 (service-public.gouv.fr, fiche
F23208). A mention you set yourself, with `FACTURX_VAT_FRANCHISE_MENTION` or `Exemption::new(..)`,
is printed as written.

## Lines at 0 % outside the franchise

A 0 % line needs a reason, carried by one invoice-level exemption (`FX-VAT-NO-EXEMPTION` otherwise):

```rust
.exemption(Exemption::reverse_charge())      // autoliquidation in France, category AE, VATEX-FR-AE
.exemption(Exemption::eu_reverse_charge())   // a service to a business elsewhere in the EU, AE, VATEX-EU-AE
.exemption(Exemption::intra_community())     // livraison intracommunautaire of goods, category K
.exemption(Exemption::export())              // export of goods outside the EU, category G
.exemption(Exemption::new("E", "your mention").code("VATEX-FR-…"))  // any other case
```

- The category is `E`, `AE`, `K`, `G` or `O`, in any case; any other is refused
  (`FX-EXEMPTION-CATEGORY`). The mention is mandatory (`FX-EXEMPTION-REASON`).
- Category `O`, outside the scope of VAT, prints « Hors champ de la TVA » and no rate. EN 16931
  forbids any VAT number on such an invoice (BR-O-02), the seller's and the customer's: it suits a
  seller with no VAT number only, and is refused by the EN 16931 validation otherwise.
- The VATEX code must be a French or European one (`VATEX-FR-…`, `VATEX-EU-…`): Factur-X refuses the
  national codes of other countries (`FX-EXEMPTION-CODE`). `VATEX-FR-FRANCHISE` is the setting's.
- An exemption no line uses is refused rather than ignored (`FX-EXEMPTION-UNUSED`): set the exempt
  lines to 0 %.
- A reverse charge, an intra-community supply and an export need the seller's VAT number
  (`FR-SELLER-VAT`); a reverse charge and an intra-community supply also need the customer's
  (refused by the EN 16931 rules BR-AE-02 and BR-K-02 otherwise).
- An intra-community supply and an export are of goods: on an invoice of services they are refused
  (`FX-EXEMPTION-NATURE`). An intra-community supply goes to a business in another EU country and
  states where and when the goods were delivered: `.delivered_to(address).delivered_on(date)`
  (`FX-EXEMPTION-DELIVERY` without the address).
- An invoice carries one exemption: an order mixing several is split into two invoices.
- The margin scheme (second-hand goods, works of art, travel agents) is not supported.

## VAT on debits

A seller of services who opted to pay VAT on debits sets `FACTURX_VAT_ON_DEBITS=true` (or
`Settings { vat_on_debits: true, .. }`). Every document then prints "Option pour le paiement de la
taxe d'après les débits", as article 242 nonies A, 11° bis of annex II to the CGI words it. Invoices
of services, mixed invoices and their credit notes also carry the VAT point date code BT-8 (`3` in
the model, `5` in CII): the VAT is due when the invoice is issued. Invoices of goods, deposit
invoices and credit notes on deposits carry no code: goods owe VAT on delivery and a deposit when it
is paid, whatever the option.

Without the option, the VAT on services is due when they are paid: the invoice carries no BT-8, and
the platform expects the seller to send a « Encaissée » status once paid, which this package does
not send.

## Foreign business customer

It has no SIREN: build it with `Customer::foreign_business`, give its VAT number, and its e-mail,
which the invoice carries as its electronic address (`FX-CUSTOMER-EMAIL` without it).

```rust
let customer = Customer::foreign_business(
    "Muster GmbH",
    Address::new("Friedrichstraße 10", "10117", "Berlin").in_country("DE"),
)
.vat_number("DE123456789")
.email("rechnung@muster.example");
let invoice = Invoice::new("F-2026-00048", date, customer)
    .nature(Nature::Services)
    .line(Line::new("Conseil", dec!(2), dec!(450), dec!(0)))
    .exemption(Exemption::eu_reverse_charge());
```

A French business customer must have a valid SIREN (`FR-BUYER-SIREN`) and, when it gives a French VAT
number, one whose key and SIREN match (`FR-BUYER-VAT`). A business in Guadeloupe, Martinique, French
Guiana, Réunion or Mayotte (country `GP`, `MQ`, `GF`, `RE`, `YT`) is a French business. VAT, and
with it the B2B e-invoicing flow, applies in Guadeloupe, Martinique and Réunion; it does not apply in
French Guiana and Mayotte (CGI, art. 294-1), where sales to businesses are e-reported: the invoice
carries the treatment `B2BINT` and the customer's e-mail instead of a directory address (DGFiP, fiche « entreprise domiciliée dans
les DROM ou les COM »). A seller established there is outside what this package covers. The
overseas collectivities (Saint-Martin, Saint-Barthélemy, Saint-Pierre-et-Miquelon, French
Polynesia, Wallis-et-Futuna, New Caledonia) are outside the flow too: give their country code and
treat their businesses as foreign ones.

## Another currency

An invoice may be in another currency, as long as the VAT is determined in euros (BOFiP,
BOI-TVA-DECLA-30-20-20-10, § 380). Give the rate with the currency: the units of that currency for
one euro, the last rate the European Central Bank published on the day the VAT is due (CGI,
art. 266, 1 bis).

```rust
let invoice = invoice.currency("USD").exchange_rate(dec!(1.0823));
```

The amounts stay in dollars; the XML adds the accounting currency EUR (BT-6) and the VAT total in
euros (BT-111), the VAT divided by the rate and rounded to the cent, as the French flow requires
(BR-FR-CO-12), and the PDF prints it under the totals. Without the rate the invoice is refused
(`FX-EXCHANGE-RATE`); a received invoice in another currency without them is reported
(`FR-CURRENCY`).

Runnable: `examples/vat_regimes.rs`.
