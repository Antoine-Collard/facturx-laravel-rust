//! The legal mentions an invoice carries.

use en16931::Date;

use crate::format::money;
use crate::identifiers::is_blank;
use crate::model::{
    Customer, DEFAULT_EARLY_PAYMENT_DISCOUNT, DEFAULT_LATE_PENALTIES,
    DEFAULT_VAT_FRANCHISE_MENTION, Exemption, Invoice, Kind, Nature, Settings,
};

/// The fixed indemnity a business customer owes when it pays late.
const RECOVERY_INDEMNITY: &str =
    "Indemnité forfaitaire pour frais de recouvrement en cas de retard de paiement : 40 €";

/// The indemnity is owed by a business only (Code de commerce, art. L441-10); the French flow
/// still wants the mention on every document (BR-FR-05).
const NO_RECOVERY_INDEMNITY: &str = "Indemnité forfaitaire pour frais de recouvrement : sans objet, le client n'agit pas pour son activité professionnelle";

const VAT_ON_DEBITS: &str = "Option pour le paiement de la taxe d'après les débits";

/// What a private person owes when paying late.
const CONSUMER_LATE_INTEREST: &str =
    "Retard de paiement : intérêts au taux légal à compter de la mise en demeure";

/// The franchise mention under the VAT franchise as of `date`: the one configured, else the CGI
/// article before 2027 and, from 1 January 2027, article L. 233-3 of the code des impositions sur
/// les biens et services, which defines the franchise from that date (ordonnance n° 2026-671).
pub(crate) fn franchise(settings: &Settings, date: Date) -> &str {
    let configured = settings.vat_franchise_mention.as_str();
    if !is_blank(configured) && configured != DEFAULT_VAT_FRANCHISE_MENTION {
        configured
    } else if date < crate::model::cibs_start() {
        DEFAULT_VAT_FRANCHISE_MENTION
    } else {
        VAT_FRANCHISE_MENTION_CIBS
    }
}

/// The franchise mention from 1 January 2027.
const VAT_FRANCHISE_MENTION_CIBS: &str =
    "TVA non applicable, art. L. 233-3 du code des impositions sur les biens et services";

/// The VAT point date code of the option for VAT on debits (BT-8), which moves the VAT on services
/// to the date of the invoice (CGI, art. 269): not on goods, which owe VAT on delivery anyway, nor
/// on a deposit or a credit note on one, whose VAT is due when the deposit is paid.
pub(crate) fn vat_on_debits(settings: &Settings, invoice: &Invoice) -> bool {
    settings.vat_on_debits
        && !settings.vat_franchise
        && !matches!(invoice.kind, Kind::Deposit | Kind::DepositCreditNote)
        && invoice.operations() != Nature::Goods
}

/// The note that carries what a third party or the customer already paid on a part of the invoice
/// (XP Z12-014, annex A, case 4). Data for the platforms, like `BAR`: the PDF prints the amount in
/// its totals.
pub(crate) const PAI: &str = "PAI";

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

/// The exemption, when a line actually uses it: one at 0 %, sold or a deposit taken back.
/// [`crate::mapping::build`] refuses an exemption without a reason, so what is printed is what the
/// XML states.
pub(crate) fn exemption(invoice: &Invoice) -> Option<&Exemption> {
    invoice.exemption.as_ref().filter(|_| {
        invoice
            .lines
            .iter()
            .chain(&crate::mapping::deposit_lines(invoice))
            .any(|l| l.vat_rate.is_zero())
    })
}

/// The mentions, in the order they are printed.
pub(crate) fn mentions(settings: &Settings, invoice: &Invoice, seller: &str) -> Vec<Mention> {
    let mut mentions = vec![Mention::plain(invoice.operations().mention())];
    // Self-billing must say so (CGI, ann. II, art. 242 nonies A, I-14°); an invoice a third party
    // issues under a mandate is advised to (BOI-TVA-DECLA-30-20-10-30, § 210). Both as a note
    // of subject DCL, where the norm's annex A puts the second.
    if invoice.self_billed {
        mentions.push(Mention::subject(
            "DCL",
            format!(
                "Autofacturation : facture établie par {} au nom et pour le compte de {seller}",
                invoice.customer.name.trim()
            ),
        ));
    } else if let Some(third_party) = invoice.issued_by.as_deref().filter(|t| !is_blank(t)) {
        mentions.push(Mention::subject(
            "DCL",
            format!(
                "Facture établie par {} au nom et pour le compte de {seller}",
                third_party.trim()
            ),
        ));
    }
    if settings.vat_franchise {
        mentions.push(Mention::plain(franchise(settings, invoice.issue_date)));
    } else if let Some(exemption) = exemption(invoice).filter(|e| !is_blank(&e.reason)) {
        mentions.push(Mention::plain(exemption.reason_on(invoice.issue_date)));
    }
    // The mention follows the option, as art. 242 nonies A, 11° bis words it; the XML code, BT-8,
    // only the documents it moves the VAT of.
    if settings.vat_on_debits && !settings.vat_franchise {
        mentions.push(Mention::plain(VAT_ON_DEBITS));
    }
    if let Some(paid) = invoice.paid
        && !invoice.coded_notes.iter().any(|note| note.subject == PAI)
    {
        mentions.push(Mention::subject(
            PAI,
            format!(
                "Montant déjà réglé : {} TTC",
                money(paid, &invoice.currency)
            ),
        ));
    }
    // The UNTDID 4451 subject codes AAB, PMD and PMT: BR-FR-05 wants all three on every document,
    // a credit note included.
    let discount = invoice
        .early_payment_discount
        .as_deref()
        .filter(|text| !is_blank(text))
        .or_else(|| Some(settings.early_payment_discount.as_str()).filter(|text| !is_blank(text)))
        .unwrap_or(DEFAULT_EARLY_PAYMENT_DISCOUNT);
    mentions.push(Mention::subject(
        "AAB",
        format!("Escompte pour paiement anticipé : {discount}"),
    ));
    // The penalties of the Code de commerce bind businesses (art. L441-10); a private person owes
    // interest at the legal rate once given formal notice (code civil, art. 1231-6).
    let penalties = if !invoice.customer.business {
        CONSUMER_LATE_INTEREST
    } else if is_blank(&settings.late_penalties) {
        DEFAULT_LATE_PENALTIES
    } else {
        settings.late_penalties.as_str()
    };
    mentions.push(Mention::subject("PMD", penalties));
    mentions.push(Mention::subject(
        "PMT",
        if invoice.customer.business {
            RECOVERY_INDEMNITY
        } else {
            NO_RECOVERY_INDEMNITY
        },
    ));
    // BT-21 BAR: the e-invoicing flow this document belongs to (BR-FR-20). It is data for the
    // platforms, not a mention to print.
    mentions.push(Mention::subject(BAR, treatment(&invoice.customer)));
    mentions
}

/// The note subject code that carries the processing treatment.
pub(crate) const BAR: &str = "BAR";

/// The treatment of the document in the e-invoicing flows: `B2B` for a business in the flow,
/// `B2BINT` for one whose sales are e-reported, abroad or in French Guiana and Mayotte, `B2C` for
/// a private person.
fn treatment(customer: &Customer) -> &'static str {
    if customer.is_in_e_invoicing_flow() {
        "B2B"
    } else if customer.business {
        "B2BINT"
    } else {
        "B2C"
    }
}
