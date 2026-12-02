//! The legal mentions an invoice carries.

use crate::identifiers::is_blank;
use crate::model::{Customer, DEFAULT_LATE_PENALTIES, Exemption, Invoice, Settings};

/// Printed word for word by a micro-business under the VAT franchise (CGI, art. 293 B).
pub(crate) const FRANCHISE: &str = "TVA non applicable, art. 293 B du code général des impôts";

/// The fixed indemnity a business customer owes when it pays late.
const RECOVERY_INDEMNITY: &str =
    "Indemnité forfaitaire pour frais de recouvrement en cas de retard de paiement : 40 €";

const NO_EARLY_PAYMENT_DISCOUNT: &str = "Escompte pour paiement anticipé : néant";

const VAT_ON_DEBITS: &str = "Option pour le paiement de la taxe d'après les débits";

/// A mention, with its UNTDID 4451 subject code when it has one.
pub(crate) struct Mention {
    pub(crate) subject: Option<&'static str>,
    pub(crate) text: String,
}

impl Mention {
    fn plain(text: impl Into<String>) -> Self {
        Self {
            subject: None,
            text: text.into(),
        }
    }

    fn subject(subject: &'static str, text: impl Into<String>) -> Self {
        Self {
            subject: Some(subject),
            text: text.into(),
        }
    }
}

/// The exemption, when a line actually uses it: one at 0 %. [`crate::mapping::build`] refuses
/// categories that carry no reason, so what is printed is what the XML states.
pub(crate) fn exemption(invoice: &Invoice) -> Option<&Exemption> {
    invoice
        .exemption
        .as_ref()
        .filter(|_| invoice.lines.iter().any(|l| l.vat_rate.is_zero()))
}

/// The mentions, in the order they are printed.
pub(crate) fn mentions(settings: &Settings, invoice: &Invoice) -> Vec<Mention> {
    let mut mentions = vec![Mention::plain(invoice.nature.mention())];
    if settings.vat_franchise {
        mentions.push(Mention::plain(FRANCHISE));
    } else {
        if let Some(exemption) = exemption(invoice).filter(|e| !is_blank(&e.reason)) {
            mentions.push(Mention::plain(exemption.reason.as_str()));
        }
        if settings.vat_on_debits {
            mentions.push(Mention::plain(VAT_ON_DEBITS));
        }
    }
    // The UNTDID 4451 subject codes AAB, PMD and PMT: BR-FR-05 wants all three on every document,
    // a credit note included. The recovery indemnity is owed by a business only (Code de commerce,
    // art. L441-10), so a private person's documents carry AAB and PMD alone.
    mentions.push(Mention::subject("AAB", NO_EARLY_PAYMENT_DISCOUNT));
    let penalties = if is_blank(&settings.late_penalties) {
        DEFAULT_LATE_PENALTIES
    } else {
        settings.late_penalties.as_str()
    };
    mentions.push(Mention::subject("PMD", penalties));
    if invoice.customer.business {
        mentions.push(Mention::subject("PMT", RECOVERY_INDEMNITY));
    }
    // BT-21 BAR: the e-invoicing flow this document belongs to (BR-FR-20). It is data for the
    // platforms, not a mention to print.
    mentions.push(Mention::subject(BAR, treatment(&invoice.customer)));
    mentions
}

/// The note subject code that carries the processing treatment.
pub(crate) const BAR: &str = "BAR";

/// The treatment of the document in the e-invoicing flows: `B2B` for a French business, `B2BINT`
/// for a foreign one, `B2C` for a private person.
fn treatment(customer: &Customer) -> &'static str {
    if customer.is_french_business() {
        "B2B"
    } else if customer.business {
        "B2BINT"
    } else {
        "B2C"
    }
}
