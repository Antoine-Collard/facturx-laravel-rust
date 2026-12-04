//! French e-invoicing (facture électronique) for Laravel Rust: Factur-X invoices, credit notes and
//! received-invoice checks.
//!
//! Issue Factur-X (ZUGFeRD-compatible) PDF/A-3 invoices that carry the EN 16931 XML
//! (profile EN 16931 only). French rules are checked before anything is issued: SIREN/SIRET, VAT
//! number, mandatory mentions, VAT franchise (art. 293 B), reverse charge. Also credit notes (avoirs),
//! deposit invoices (acomptes), discounts, gap-free numbering in your database, archive and mail of
//! the PDF, and inspection of invoices you receive. It talks to your plateforme agréée through the
//! AFNOR XP Z12-013 API ([`platform`]), and writes e-reporting files ([`ereporting`]) and
//! life-cycle statuses ([`status`]).
//!
//! The pages of the package are in its `docs/` folder, which `laravel facturx:docs` prints (index:
//! `docs/llms.txt`); `laravel facturx:skill` installs a skill for coding agents. Every task below is
//! a compiled program in `examples/`.
//!
//! # Issue an invoice
//!
//! Register `FacturXServiceProvider` in `src/app.rs`, describe the seller in `.env` (see
//! [Configuration](#configuration)), then render the invoice from a handler:
//!
#![cfg_attr(feature = "pdf", doc = "```")]
#![cfg_attr(not(feature = "pdf"), doc = "```ignore")]
//! use laravel::container::Inject;
//! use facturx_laravel_rust::{Address, Customer, Date, FacturX, Invoice, InvoicePdf, Line, Nature};
//! use rust_decimal::dec;
//!
//! pub async fn show(facturx: Inject<FacturX>) -> laravel::Result<InvoicePdf> {
//!     let customer = Customer::business(
//!         "Globex SAS",
//!         "222222226",
//!         Address::new("5 avenue des Tilleuls", "75011", "Paris"),
//!     );
//!     let invoice = Invoice::new("F-2026-00042", Date::new(2026, 12, 2)?, customer)
//!         .nature(Nature::Services) // mandatory: Goods, Services or Mixed
//!         .line(Line::new("Accompagnement, décembre", dec!(1), dec!(1500), dec!(20)));
//!
//!     facturx.pdf(&invoice).await
//! }
//! ```
//!
//! # Credit note (avoir)
//!
//! [`Invoice::credit_note`] names the invoice it corrects and is owed to the customer.
//!
//! # Deposit invoice (acompte) and final invoice
//!
//! [`Invoice::deposit`] issues the acompte; [`Invoice::deducts_deposit`] takes it back on the final
//! invoice as a line of quantity −1, before VAT and per rate, so the final invoice states only the
//! VAT still owed.
//!
//! # Discounts
//!
//! [`Discount::percent`] and [`Discount::amount`], on a [`Line`] or on the whole invoice.
//!
//! # VAT cases
//!
//! The franchise (`FACTURX_VAT_FRANCHISE`), VAT on debits (`FACTURX_VAT_ON_DEBITS`), and
//! [`Exemption::reverse_charge`], [`Exemption::eu_reverse_charge`],
//! [`Exemption::intra_community`] and [`Exemption::export`] for lines at 0 %.
//!
//! # Subscriptions
//!
//! [`Invoice::period`] states the period an invoice covers (BG-14) and [`Invoice::contract`] the
//! contract (BT-12). [`Invoice::payment`] takes [`Payment::direct_debit`], a SEPA direct debit under
//! the customer's mandate (with `FACTURX_SEPA_CREDITOR_ID`), or [`Payment::card_ending`], a bank
//! card; a SEPA transfer to `FACTURX_IBAN` otherwise.
//!
//! # Marketplaces and billing mandates
//!
//! [`Payment::intermediary`] names the marketplace that collected the payment as payee (BG-10);
//! [`Invoice::issued_by`] states the third party that issues under a billing mandate;
//! [`Invoice::self_billed`] makes a self-billed invoice (types 389, 261, 500, « Autofacturation »).
//!
//! # Plateforme agréée, e-reporting, statuses
//!
//! [`platform::Platform`] sends invoices, statuses and reports, follows their acknowledgement,
//! collects what you receive and reads the e-invoicing directory (`FACTURX_PLATFORM_*`).
//! [`ereporting::TransactionsReport`] and [`ereporting::PaymentsReport`] write flux 10: B2C sales
//! per day, international invoices and their payments. [`status::Status`] writes the CDAR
//! statuses: 212 Encaissée, 210 Refusée and the optional ones.
//!
//! # Number invoices without gaps
//!
//! `FacturX::next_number`, with the `database` feature: `F-2026-00042`, in the transaction that saves
//! the invoice.
//!
//! # Archive and mail
//!
//! [`FacturX::archive`] files the PDF on a disk and [`FacturX::mail`] sends it (feature `pdf`).
//!
//! # Validate a received invoice
//!
//! [`FacturX::inspect`] reads a Factur-X or `ZUGFeRD` PDF, CII or UBL and checks it against the
//! EN 16931 rules of [`en16931`] and, for a French seller or buyer, the French rules of [`french`]
//! (codes `FR-*`: identifiers, VAT numbers and rates, number format, decimals, dates, currency,
//! directory addresses, due date, franchise). Those are this crate's own checks, not the full
//! "BR-FR" schematron of the French flow (FNFE-MPE, XP Z12-012).
//!
//! With the feature `official-rules`, `OfficialRules::inspect` runs that schematron too, in its
//! version 1.4.0.04 (pure Rust, no Java), when a received invoice must meet every rule of the
//! French flow; `laravel facturx:rules` downloads it once from its publisher.
//!
//! # Configuration
//!
//! The seller and the defaults come from `.env`. Required to issue an invoice:
//! `FACTURX_SELLER_NAME`, `FACTURX_SELLER_SIREN`, `FACTURX_SELLER_STREET`,
//! `FACTURX_SELLER_POST_CODE`, `FACTURX_SELLER_CITY`, and `FACTURX_SELLER_VAT_NUMBER` on an
//! invoice that charges VAT; [`Error::SellerNotConfigured`] names what is missing.
//!
//! Optional: `FACTURX_SELLER_SIRET`, `FACTURX_SELLER_LEGAL_FORM`, `FACTURX_SELLER_REGISTRATION`,
//! `FACTURX_SELLER_ELECTRONIC_ADDRESS`, `FACTURX_SELLER_EMAIL`, `FACTURX_SELLER_PHONE`,
//! `FACTURX_SELLER_COUNTRY`, `FACTURX_IBAN`, `FACTURX_BIC`, `FACTURX_SEPA_CREDITOR_ID`,
//! `FACTURX_PAYMENT_DAYS`,
//! `FACTURX_VAT_FRANCHISE`, `FACTURX_VAT_FRANCHISE_MENTION`, `FACTURX_VAT_ON_DEBITS`,
//! `FACTURX_LATE_PENALTIES`, `FACTURX_EARLY_PAYMENT_DISCOUNT`, `FACTURX_TEMPLATE`,
//! `FACTURX_PREFIX`, `FACTURX_CREDIT_NOTE_PREFIX`, `FACTURX_DEPOSIT_PREFIX`, `FACTURX_DISK` and
//! `FACTURX_DIRECTORY`; for the platform, `FACTURX_PLATFORM_FLOW_URL`,
//! `FACTURX_PLATFORM_DIRECTORY_URL`, `FACTURX_PLATFORM_TOKEN` (or `FACTURX_PLATFORM_TOKEN_URL`,
//! `FACTURX_PLATFORM_CLIENT_ID`, `FACTURX_PLATFORM_CLIENT_SECRET`),
//! `FACTURX_PLATFORM_ORGANIZATION_ID` and `FACTURX_PLATFORM_ID`. Their defaults and meaning are in `docs/setup.md` (`laravel facturx:docs`
//! prints where the pages are).
//!
//! # Test with `FacturX::fake()`
//!
//! [`FacturX::fake`] checks for real, records instead of rendering, and numbers in memory. Fake the
//! disk and the mailer with `laravel::storage::fake("local")` and `laravel::mail::fake()`.
//!
//! # What it does not do
//!
//! Produce the MINIMUM, BASIC and EXTENDED profiles, or talk to a platform that has only its own
//! API.
//!
//! The invoice model and the rules are [`en16931`]'s and [`en16931_formats`]'s, re-exported for
//! anything this crate does not wrap.

mod commands;
mod config;
mod date;
mod decimal;
pub mod ereporting;
mod error;
mod format;
pub mod french;
pub mod identifiers;
mod mapping;
mod mentions;
mod model;
#[cfg(feature = "database")]
mod numbering;
pub mod platform;
mod provider;
#[cfg(feature = "pdf")]
mod render;
mod service;
mod skill;
pub mod status;
mod template;
pub mod view;

pub use config::FacturXConfig;
pub use date::today;
pub use error::Error;
pub use model::{
    Address, CodedNote, Corrects, Customer, DEFAULT_EARLY_PAYMENT_DISCOUNT, DEFAULT_LATE_PENALTIES,
    DEFAULT_TEMPLATE, DEFAULT_VAT_FRANCHISE_MENTION, Delivery, DepositPaid, Discount, Exemption,
    Invoice, Kind, Line, Nature, Payment, Period, Prefixes, Seller, Settings,
};
pub use provider::FacturXServiceProvider;
#[cfg(feature = "pdf")]
pub use render::Typst;
#[cfg(feature = "pdf")]
pub use service::InvoicePdf;
#[cfg(feature = "official-rules")]
pub use service::OfficialRules;
pub use service::{FacturX, Inspection, Official, OfficialFinding, OfficialReport, Prepared};

pub use en16931;
pub use en16931::Date;
pub use en16931_formats;
pub use rust_decimal::Decimal;
