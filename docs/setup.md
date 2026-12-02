# Setup

facturx-laravel-rust issues French Factur-X e-invoices (factures électroniques) from a Laravel Rust
application: a PDF/A-3 carrying the EN 16931 CII XML, in the Factur-X profile EN 16931 only. The
MINIMUM, BASIC and EXTENDED profiles are not produced, and transmission through a *plateforme
agréée* is out of scope.

Requires Rust: rust-version 1.99 or later, and `laravel-rust` 0.1.4.

## Install

```shell
cargo add facturx-laravel-rust
cargo add rust_decimal --features macros   # for the dec! macro used in the examples
```

| Feature | Default | Gates |
|---|---|---|
| `pdf` | yes | `FacturX::pdf`, `pdf_with`, `archive`, `mail`, `InvoicePdf` and the Typst rendering |
| `database` | no | `FacturX::next_number` and the migration of the `facturx_sequences` table |

Without `pdf`, `prepare`, `xml`, `embed` and `inspect` remain.

`database` needs a database backend to compile, and the application picks it: enable one of
Laravel Rust's `database-sqlite`, `database-postgres` or `database-mysql` features in the
application's own `Cargo.toml`.

## Register the provider

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(facturx_laravel_rust::FacturXServiceProvider);
    })
```

The provider registers `FacturX` in the container, the `facturx` configuration, the migration (with
`database`) and the commands `facturx:template`, `facturx:check`, `facturx:skill` and `facturx:docs`.

## Describe the seller in `.env`

```dotenv
FACTURX_SELLER_NAME="Atelier Exemple SAS"
FACTURX_SELLER_SIREN=111111118
FACTURX_SELLER_SIRET=11111111800019
FACTURX_SELLER_VAT_NUMBER=FR44111111118
FACTURX_SELLER_LEGAL_FORM="SAS au capital de 10 000 €"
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
| `FACTURX_SELLER_VAT_NUMBER` | | Required unless `FACTURX_VAT_FRANCHISE=true` |
| `FACTURX_SELLER_LEGAL_FORM` | | Printed in the footer |
| `FACTURX_SELLER_ELECTRONIC_ADDRESS` | the SIREN | The seller's address in the e-invoicing directory (BT-34, scheme 0225); set it only when the directory lists another one, which starts with the SIREN; checked at boot |
| `FACTURX_SELLER_EMAIL` | | Printed as a contact; replies to the mailed invoice go there |
| `FACTURX_SELLER_PHONE` | | Printed |
| `FACTURX_SELLER_COUNTRY` | `FR` | ISO 3166-1 alpha-2 |
| `FACTURX_IBAN` | | Payment by SEPA transfer; the checksum is verified at boot |
| `FACTURX_BIC` | | With the IBAN |
| `FACTURX_PAYMENT_DAYS` | `30` | Due date when an invoice states none |
| `FACTURX_VAT_FRANCHISE` | `false` | Micro-business under art. 293 B du CGI: no VAT |
| `FACTURX_VAT_ON_DEBITS` | `false` | Prints the VAT-on-debits option |
| `FACTURX_LATE_PENALTIES` | `DEFAULT_LATE_PENALTIES` | The penalty mention; blank means the default, "Pénalités de retard : trois fois le taux d'intérêt légal, exigibles sans rappel" |
| `FACTURX_TEMPLATE` | `facturx.invoice` | Template in `resources/pdf` |
| `FACTURX_PREFIX` | `F` | Prefix of invoice numbers |
| `FACTURX_CREDIT_NOTE_PREFIX` | `A` | Prefix of credit-note numbers |
| `FACTURX_DEPOSIT_PREFIX` | `FA` | Prefix of deposit-invoice numbers |
| `FACTURX_DISK` | `local` | Disk `archive` files the PDFs on |
| `FACTURX_DIRECTORY` | `factures` | Directory on that disk, then one per year |

The application refuses to boot on a SIREN, SIRET or IBAN whose check digit is wrong, or an electronic
address that does not start with the SIREN (`FX-BOOT-SIREN`, `FX-BOOT-SIRET`, `FX-BOOT-IBAN`,
`FX-BOOT-ADDRESS`). An application that only receives invoices needs no seller at all.
A missing required variable is reported as `FX-SELLER` when the first invoice is issued.

Outside an application, `FacturX::new(seller, settings)` builds the service from a `Seller` and
`Settings`, and `FacturX::from_config(&config)` from a `FacturXConfig`.

## Invoice numbers

`F-2026-00042`: prefix, year, five digits. `FacturX::next_number` writes them (see `numbering.md`);
a number you choose yourself is accepted as is.

## Out of scope

Transmission to a plateforme agréée and the profiles MINIMUM, BASIC and EXTENDED.
