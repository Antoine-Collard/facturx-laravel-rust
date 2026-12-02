//! French e-invoicing (facture électronique) for Laravel Rust: Factur-X invoices, credit notes and
//! received-invoice checks.
//!
//! Issue Factur-X (ZUGFeRD-compatible) PDF/A-3 invoices that carry the EN 16931 XML
//! (profile EN 16931 only). French rules are checked before anything is issued: SIREN/SIRET, VAT
//! number, mandatory mentions, VAT franchise (art. 293 B), reverse charge. Also credit notes (avoirs),
//! deposit invoices (acomptes), discounts, gap-free numbering in your database, archive and mail of
//! the PDF, and inspection of invoices you receive. It produces and checks invoices; it does not
//! transmit them to a plateforme agréée.
//!
//! The pages of the package are in its `docs/` folder, which `laravel facturx:docs` prints (index:
//! `docs/llms.txt`); `laravel facturx:skill` installs a skill for coding agents. Every task below is
//! a compiled program in `examples/`.
//!
//! # Issue an invoice
//!
//! ```ignore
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
//! [`FacturX::inspect`] reads a Factur-X or `ZUGFeRD` PDF, CII or UBL and checks EN 16931 and the French rules.
//!
//! # Test with `FacturX::fake()`
//!
//! [`FacturX::fake`] checks for real, records instead of rendering, and numbers in memory. Fake the
//! disk and the mailer with `laravel::storage::fake("local")` and `laravel::mail::fake()`.
//!
//! # What it does not do
//!
//! Transmit invoices to a plateforme agréée, or produce the MINIMUM, BASIC and EXTENDED profiles.
//!
//! The invoice model and the rules are [`en16931`]'s and [`en16931_formats`]'s, re-exported for
//! anything this crate does not wrap.

mod commands;
mod config;
mod date;
mod decimal;
mod error;
mod format;
pub mod french;
pub mod identifiers;
mod mapping;
mod mentions;
mod model;
#[cfg(feature = "database")]
mod numbering;
mod provider;
mod service;
mod skill;
mod template;
pub mod view;

pub use config::FacturXConfig;
pub use date::today;
pub use error::Error;
pub use model::{
    Address, CodedNote, Corrects, Customer, DEFAULT_EARLY_PAYMENT_DISCOUNT, DEFAULT_LATE_PENALTIES,
    DEFAULT_TEMPLATE, DEFAULT_VAT_FRANCHISE_MENTION, Delivery, DepositPaid, Discount, Exemption,
    Invoice, Kind, Line, Nature, Prefixes, Seller, Settings,
};
pub use provider::FacturXServiceProvider;
#[cfg(feature = "pdf")]
pub use service::InvoicePdf;
pub use service::{FacturX, Inspection, Prepared};

pub use en16931;
pub use en16931::Date;
pub use en16931_formats;
pub use rust_decimal::Decimal;
