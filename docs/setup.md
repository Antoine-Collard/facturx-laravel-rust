# Setup

facturx-laravel-rust issues French Factur-X e-invoices (factures électroniques) from a Laravel Rust
application: a PDF/A-3 carrying the EN 16931 CII XML, in the Factur-X profile EN 16931 only, and
sends them through the application's *plateforme agréée* (AFNOR XP Z12-013, see `platform.md`).
The MINIMUM, BASIC and EXTENDED profiles are not produced.

Requires Rust: rust-version 1.99 or later, and `laravel-rust` 0.4. Version 0.5 of this package is
the one for `laravel-rust` 0.2, and version 0.4 the one for 0.1.

## Install

```shell
cargo add facturx-laravel-rust
cargo add rust_decimal --features macros   # for the dec! macro used in the examples
```

| Feature | Default | Gates |
|---|---|---|
| `pdf` | yes | `FacturX::pdf`, `pdf_with`, `archive`, `mail`, `InvoicePdf` and the Typst rendering |
| `database` | no | `FacturX::next_number` and the migration of the `facturx_sequences` table |
| `official-rules` | no | `OfficialRules` and `laravel facturx:rules`: the official French rules on received invoices (see `receive.md`) |

Without `pdf`, `prepare`, `xml`, `embed` and `inspect` remain.

`database` needs a database backend to compile, and the application picks it: enable one of
Laravel Rust's `database-sqlite`, `database-postgres` or `database-mysql` features in the
application's own `Cargo.toml`. `database-mysql` also serves MariaDB, which the URL must name:
`DATABASE_URL=mariadb://…`.

## Register the provider

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(facturx_laravel_rust::FacturXServiceProvider);
    })
```

The provider registers `FacturX` in the container, the `facturx` configuration, the migration (with
`database`) and the commands `facturx:template`, `facturx:check`, `facturx:skill` and `facturx:docs`;
with `official-rules`, also `OfficialRules` and the command `facturx:rules`.

## Describe the seller in `.env`

```dotenv
FACTURX_SELLER_NAME="Atelier Exemple SAS"
FACTURX_SELLER_SIREN=111111118
FACTURX_SELLER_SIRET=11111111800019
FACTURX_SELLER_VAT_NUMBER=FR44111111118
FACTURX_SELLER_LEGAL_FORM="SAS au capital de 10 000 €"
FACTURX_SELLER_REGISTRATION="RCS Lyon 111 111 118"
FACTURX_SELLER_STREET="12 rue des Lilas"
FACTURX_SELLER_POST_CODE=69003
FACTURX_SELLER_CITY="Lyon"
FACTURX_SELLER_EMAIL=factures@atelier-exemple.fr
FACTURX_IBAN=FR7630006000011234567890189
FACTURX_BIC=AGRIFRPPXXX
```

| Variable | Default | Meaning |
|---|---|---|
| `FACTURX_SELLER_NAME` | | Required to issue invoices |
| `FACTURX_SELLER_SIREN` | | Required; the check digit is verified at boot |
| `FACTURX_SELLER_STREET` | | Required |
| `FACTURX_SELLER_POST_CODE` | | Required |
| `FACTURX_SELLER_CITY` | | Required |
| `FACTURX_SELLER_SIRET` | | Printed and carried in the XML; the check digit is verified at boot |
| `FACTURX_SELLER_VAT_NUMBER` | | Required on an invoice that charges VAT, a reverse charge, an intra-community supply or an export (`FR-SELLER-VAT`); only a seller under the franchise, or exempt and charging no VAT, goes without |
| `FACTURX_SELLER_LEGAL_FORM` | | Legal form and share capital, printed in the footer and carried as BT-33. An individual entrepreneur writes `EI` here and after its name in `FACTURX_SELLER_NAME` |
| `FACTURX_SELLER_REGISTRATION` | | The register entry with the city of its registry, `RCS Lyon 111 111 118` or `RM 69`: mandatory for a registered business (Code de commerce, art. R123-237); printed in the footer and carried as BT-33 |
| `FACTURX_SELLER_ELECTRONIC_ADDRESS` | the SIREN | The seller's address in the e-invoicing directory (BT-34, scheme 0225); set it only when the directory lists another one, the SIREN followed by `_` (`SIREN_SIRET`, `SIREN_SUFFIXE`…); checked at boot |
| `FACTURX_SELLER_EMAIL` | | Printed as a contact; replies to the mailed invoice go there |
| `FACTURX_SELLER_PHONE` | | Printed |
| `FACTURX_SELLER_COUNTRY` | `FR` | ISO 3166-1 alpha-2 |
| `FACTURX_IBAN` | | Payment by SEPA transfer; the checksum is verified at boot |
| `FACTURX_BIC` | | With the IBAN |
| `FACTURX_SEPA_CREDITOR_ID` | | The SEPA creditor identifier (ICS, BT-90) the bank assigned, `FR72ZZZ123456`: needed to invoice by direct debit (see `subscriptions.md`); checked at boot |
| `FACTURX_PAYMENT_DAYS` | `30` | Due date when an invoice states none. For a French business customer, a due date past 60 days after the invoice, or 45 days end of month, is refused (`FX-DUE-DATE-LIMIT`, Code de commerce, art. L441-10) unless the invoice states a sector derogation with `.derogatory_payment_term()` (art. L441-11) |
| `FACTURX_VAT_FRANCHISE` | `false` | Micro-business under the VAT franchise: no VAT |
| `FACTURX_VAT_FRANCHISE_MENTION` | `DEFAULT_VAT_FRANCHISE_MENTION` | A franchise mention of your own. By default the invoice date decides: "TVA non applicable, art. 293 B du code général des impôts" before 2027, "TVA non applicable, art. L. 233-3 du code des impositions sur les biens et services" from 1 January 2027 (see `vat-regimes.md`) |
| `FACTURX_VAT_ON_DEBITS` | `false` | The seller opted for VAT on debits: printed on every document, and carried in the XML on invoices of services (BT-8, code 5 in CII). Without it, the VAT on services is due when they are paid, and the platform expects a « Encaissée » status from the seller |
| `FACTURX_LATE_PENALTIES` | `DEFAULT_LATE_PENALTIES` | The penalty mention; blank means the default, "Pénalités de retard : trois fois le taux d'intérêt légal, exigibles sans rappel", the legal floor. A rate of your own may not be lower (Code de commerce, art. L441-10); the package prints the text as given and cannot read a rate in it |
| `FACTURX_EARLY_PAYMENT_DISCOUNT` | `néant` | The early-payment discount conditions (note AAB), e.g. "2 % pour paiement sous 10 jours ; la taxe déductible est limitée au prix effectivement payé"; `Invoice::early_payment_discount(..)` sets them for one invoice. An early-payment discount is not a `Discount`, which lowers the price and the VAT base |
| `FACTURX_TEMPLATE` | `facturx.invoice` | Template in `resources/pdf` |
| `FACTURX_PREFIX` | `F` | Prefix of invoice numbers |
| `FACTURX_CREDIT_NOTE_PREFIX` | `A` | Prefix of credit-note numbers |
| `FACTURX_DEPOSIT_PREFIX` | `FA` | Prefix of deposit-invoice numbers |
| `FACTURX_DISK` | `local` | Disk `archive` files the PDFs on |
| `FACTURX_DIRECTORY` | `factures` | Directory on that disk, then one per year |
| `FACTURX_PLATFORM_FLOW_URL` | | The Flow Service of your *plateforme agréée* (AFNOR XP Z12-013), without `/v1` (see `platform.md`) |
| `FACTURX_PLATFORM_DIRECTORY_URL` | | Its Directory Service, to look companies up in the e-invoicing directory |
| `FACTURX_PLATFORM_TOKEN` | | A bearer token the platform issued; or the three variables below |
| `FACTURX_PLATFORM_TOKEN_URL`, `FACTURX_PLATFORM_CLIENT_ID`, `FACTURX_PLATFORM_CLIENT_SECRET` | | The OAuth2 client the platform gave you: the token is requested and renewed when it expires |
| `FACTURX_PLATFORM_ORGANIZATION_ID` | | The company acted for, when an accountant or a software publisher holds the platform account for several |
| `FACTURX_PLATFORM_ID` | | The platform's registration number (4 characters), which e-reporting files and life-cycle statuses name as their sender |

The application refuses to boot on a SIREN, SIRET, IBAN or SEPA creditor identifier whose check is
wrong, or an electronic address that is not the SIREN or the SIREN followed by `_` (`FX-BOOT-SIREN`,
`FX-BOOT-SIRET`, `FX-BOOT-IBAN`, `FX-BOOT-CREDITOR-ID`, `FX-BOOT-ADDRESS`). An application that only receives invoices needs no seller at all.
A missing required variable is reported as `FX-SELLER` when the first invoice is issued.

Outside an application, `FacturX::new(seller, settings)` builds the service from a `Seller` and
`Settings`, and `FacturX::from_config(&config)` from a `FacturXConfig`.

## Several sellers

A SaaS that invoices on behalf of its customers, or a marketplace that issues invoices for its
sellers, keeps each seller in its database rather than in `.env`. Build one service per seller,
when it is needed:

```rust
use facturx_laravel_rust::{Address, FacturX, Prefixes, Seller, Settings};

fn facturx_for(tenant: &Tenant) -> FacturX {
    let seller = Seller {
        name: tenant.name.clone(),
        siren: tenant.siren.clone(),
        vat_number: tenant.vat_number.clone(),
        address: Address::new(&tenant.street, &tenant.post_code, &tenant.city),
        iban: tenant.iban.clone(),
        ..Seller::default()
    };
    let settings = Settings {
        // One gap-free series per seller: its own prefixes.
        prefixes: Prefixes {
            invoice: format!("F{}", tenant.code),
            credit_note: format!("A{}", tenant.code),
            deposit: format!("FA{}", tenant.code),
        },
        ..Settings::default()
    };
    FacturX::new(seller, settings)
}
```

- Every check runs on that seller: its SIREN, VAT number and IBAN, as at boot for the `.env` one.
- `next_number` keeps one series per prefix and year, so each seller's numbers stay gap-free and
  apart (BOI-TVA-DECLA-30-20-20-10, § 120-130, for invoices issued in another company's name).
- An invoice issued in the seller's name by the platform says so with `.issued_by(..)`, and
  self-billing with `.self_billed()` (see `marketplaces.md`).

## Invoice numbers

`F-2026-00042`: prefix, year, five digits. `FacturX::next_number` writes them (see `numbering.md`);
a number you choose yourself is accepted as is, and is then yours to keep unique.

## What the package does not do

These are out of scope; an invoice that needs them must be issued another way.

- A platform API other than the AFNOR XP Z12-013 one: a platform that has only its own API needs
  its own client. Webhook calls are not verified: the norm leaves their signature unspecified.
- The Factur-X profiles MINIMUM, BASIC and EXTENDED (EXTENDED-CTC-FR included): no payer, factor
  or several payees, no structured third-party invoicer (a mandate is stated as a note), no order
  or prior-invoice reference per line, no sub-lines.
- Billing frameworks other than `1`, `2` and `4`: no subcontracting or co-contracting (`S5`, `S6`),
  no invoice of VAT already collected (`B7`, `S7`, `M7`), no multi-vendor invoice (`8`) and no
  netting self-billing (`9`).
- Document types other than 380, 381, 386, 503 and their self-billed twins 389, 261, 500: no
  factored invoice (393) or corrective invoice (384).
- The margin scheme (second-hand goods, works of art, travel agents), new means of transport, a
  tax representative, members of a single taxable person (assujetti unique), and the
  auto-entrepreneur and liquidation mentions; add a mention that applies to you with
  `Invoice::note(..)`, such as the professional insurance a craftsman must state.
- Customers outside the e-invoicing directory (a French business that is not liable to VAT or not
  registered), whose sales go to e-reporting instead: the package addresses every French business
  through the directory. Its e-reporting takes sales to private persons and to businesses
  established abroad, in French Guiana or in Mayotte.
- A generic item name kept apart from its detail for professional secrecy (BT-153 and BT-154), a
  project or invoiced object reference (BT-11, BT-18), a period per line (BG-26), and means of
  payment other than a SEPA transfer, a SEPA direct debit and a bank card (cheque, cash, a non-SEPA
  transfer).
- A balance in the customer's favour on an invoice: issue a credit note.
- Arrhes, which are outside the scope of VAT, and multi-purpose vouchers: neither is an invoice.

The package does not know whether the seller is registered at the RCS or the RM, nor whether the
delivery address differs from the billing address: set `FACTURX_SELLER_REGISTRATION` and
`.delivered_to(..)` when they apply.
