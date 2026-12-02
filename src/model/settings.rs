use serde::{Deserialize, Serialize};

use super::Kind;

/// The legal floor for late-payment penalties: three times the legal interest rate.
pub const DEFAULT_LATE_PENALTIES: &str =
    "Pénalités de retard : trois fois le taux d'intérêt légal, exigibles sans rappel";

/// The template rendered by default: the bundled one, or its published copy.
pub const DEFAULT_TEMPLATE: &str = "facturx.invoice";

/// How the seller invoices: payment terms, VAT regime, numbering, template and archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Days between the invoice date and its due date, when an invoice states none.
    pub payment_days: u16,
    /// The seller is under the VAT franchise (art. 293 B du CGI): no VAT is charged.
    pub vat_franchise: bool,
    /// The seller opted to pay VAT on debits.
    pub vat_on_debits: bool,
    /// The late-payment penalty mention.
    pub late_penalties: String,
    /// The Typst template the PDF is rendered from, in `resources/pdf`.
    pub template: String,
    /// Number prefixes, one per kind of document.
    pub prefixes: Prefixes,
    /// The storage disk issued invoices are archived on.
    pub archive_disk: String,
    /// The directory on that disk, under which each year has its own.
    pub archive_directory: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            payment_days: 30,
            vat_franchise: false,
            vat_on_debits: false,
            late_penalties: DEFAULT_LATE_PENALTIES.to_owned(),
            template: DEFAULT_TEMPLATE.to_owned(),
            prefixes: Prefixes::default(),
            archive_disk: "local".to_owned(),
            archive_directory: "factures".to_owned(),
        }
    }
}

/// Number prefixes, one series per kind of document and per year: `F-2026-00042`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(missing_docs, reason = "one prefix per kind of document")]
pub struct Prefixes {
    pub invoice: String,
    pub credit_note: String,
    pub deposit: String,
}

impl Default for Prefixes {
    fn default() -> Self {
        Self {
            invoice: "F".to_owned(),
            credit_note: "A".to_owned(),
            deposit: "FA".to_owned(),
        }
    }
}

impl Prefixes {
    /// The prefix of a kind of document.
    #[must_use]
    pub fn of(&self, kind: Kind) -> &str {
        match kind {
            Kind::Invoice => &self.invoice,
            Kind::CreditNote => &self.credit_note,
            Kind::Deposit => &self.deposit,
        }
    }
}
