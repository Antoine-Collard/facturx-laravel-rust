//! Life-cycle statuses of an invoice (flux 6, CDAR): what the buyer and the seller say about it
//! after it was sent. Their platforms exchange these statuses, and transmit the mandatory ones to
//! the administration:
//!
//! - **212 Encaissée**: the seller collected all or part of it. It is mandatory where VAT is due
//!   on receipt (services), and carries the amount collected per rate, VAT included.
//! - **210 Refusée**: the buyer refuses it. It is mandatory, with a reason and a comment.
//! - **204 to 209 and 211**: optional statuses between the parties (taken over, approved,
//!   disputed, suspended…).
//!
//! The format is the `DGFiP`'s (external specifications v3.2, annex 2), and the FNFE-MPE rule set
//! `fr-ctc-cdar` checks it. A status goes to the platform as a flow of syntax `CDAR`
//! ([`Document::new`](crate::platform::Document::new) recognizes it).

use std::fmt::Write as _;

use en16931::invoice::Party;
use en16931::{Date, Percentage};
use rust_decimal::{Decimal, RoundingStrategy};

use crate::ereporting::{escape, now};
use crate::error::Error;
use crate::french::registered_siren;
use crate::identifiers::is_blank;

/// Who sets each status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Author {
    Seller,
    Buyer,
}

/// A status code, its label, who sets it, and the reasons it accepts (FNFE-MPE, CL-09).
struct Kind {
    code: u16,
    label: &'static str,
    author: Author,
    reasons: &'static [&'static str],
}

const REFUSAL_REASONS: &[&str] = &[
    "TX_TVA_ERR",
    "MONTANTTOTAL_ERR",
    "CALCUL_ERR",
    "NON_CONFORME",
    "DOUBLON",
    "DEST_ERR",
    "TRANSAC_INC",
    "EMMET_INC",
    "CONTRAT_TERM",
    "DOUBLE_FACT",
    "CMD_ERR",
    "ADR_ERR",
    "REF_CT_ABSENT",
];

const PARTIAL_REASONS: &[&str] = &[
    "AUTRE",
    "CMD_ERR",
    "SIRET_ERR",
    "CODE_ROUTAGE_ERR",
    "REF_CT_ABSENT",
    "REF_ERR",
    "PU_ERR",
    "REM_ERR",
    "QTE_ERR",
    "ART_ERR",
    "MODPAI_ERR",
    "QUALITE_ERR",
    "LIVR_INCOMP",
];

const DISPUTE_REASONS: &[&str] = &[
    "AUTRE",
    "COORD_BANC_ERR",
    "TX_TVA_ERR",
    "MONTANTTOTAL_ERR",
    "CALCUL_ERR",
    "NON_CONFORME",
    "DOUBLON",
    "DEST_INC",
    "DEST_ERR",
    "TRANSAC_INC",
    "EMMET_INC",
    "CONTRAT_TERM",
    "DOUBLE_FACT",
    "CMD_ERR",
    "ADR_ERR",
    "SIRET_ERR",
    "CODE_ROUTAGE_ERR",
    "REF_CT_ABSENT",
    "REF_ERR",
    "PU_ERR",
    "REM_ERR",
    "QTE_ERR",
    "ART_ERR",
    "MODPAI_ERR",
    "QUALITE_ERR",
    "LIVR_INCOMP",
];

const SUSPENSION_REASONS: &[&str] = &[
    "JUSTIF_ABS",
    "COORD_BANC_ERR",
    "CMD_ERR",
    "SIRET_ERR",
    "CODE_ROUTAGE_ERR",
    "REF_CT_ABSENT",
    "REF_ERR",
];

const fn kind(
    code: u16,
    label: &'static str,
    author: Author,
    reasons: &'static [&'static str],
) -> Kind {
    Kind {
        code,
        label,
        author,
        reasons,
    }
}

const TAKEN_OVER: Kind = kind(204, "Prise en charge", Author::Buyer, &[]);
const APPROVED: Kind = kind(205, "Approuvée", Author::Buyer, &[]);
const PARTLY_APPROVED: Kind = kind(
    206,
    "Approuvée partiellement",
    Author::Buyer,
    PARTIAL_REASONS,
);
const DISPUTED: Kind = kind(207, "En litige", Author::Buyer, DISPUTE_REASONS);
const SUSPENDED: Kind = kind(208, "Suspendue", Author::Buyer, SUSPENSION_REASONS);
const COMPLETED: Kind = kind(209, "Complétée", Author::Seller, &[]);
const REFUSED: Kind = kind(210, "Refusée", Author::Buyer, REFUSAL_REASONS);
const PAYMENT_SENT: Kind = kind(211, "Paiement transmis", Author::Buyer, &[]);
const COLLECTED: Kind = kind(212, "Encaissée", Author::Seller, &[]);

/// A life-cycle status of an invoice, set by its seller or its buyer.
///
/// ```
/// # fn status(invoice: &facturx_laravel_rust::en16931::Invoice) -> Result<(), Box<dyn std::error::Error>> {
/// use facturx_laravel_rust::status::Status;
/// use facturx_laravel_rust::Date;
///
/// // The seller was paid in full: 212, the amount per rate.
/// let xml = Status::collected(invoice, Date::new(2026, 12, 10)?)?.platform("0042").xml()?;
/// # Ok(()) }
/// ```
#[derive(Debug, Clone)]
pub struct Status {
    kind: &'static Kind,
    number: String,
    type_code: String,
    issued: Date,
    received: Date,
    seller: Side,
    buyer: Side,
    reason: Option<String>,
    comment: Option<String>,
    amounts: Vec<(&'static str, Decimal, Decimal)>,
    platform: String,
    id: Option<String>,
    at: Option<(Date, u32)>,
    on: Date,
}

impl std::fmt::Debug for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.code, self.label)
    }
}

/// A party to the invoice, as the status names it.
#[derive(Debug, Clone, Default)]
struct Side {
    siren: Option<String>,
    name: String,
    address: Option<(String, String)>,
}

impl Side {
    fn of(party: &Party) -> Self {
        Self {
            siren: registered_siren(party),
            name: party.name.clone().unwrap_or_default(),
            address: party.electronic_address.as_ref().map(|address| {
                (
                    address.scheme().unwrap_or("0225").to_owned(),
                    address.content().to_owned(),
                )
            }),
        }
    }
}

impl Status {
    fn new(kind: &'static Kind, invoice: &en16931::Invoice, on: Date) -> Self {
        let issued = invoice.issue_date.unwrap_or(on);
        Self {
            kind,
            number: invoice.number.clone().unwrap_or_default(),
            type_code: invoice
                .type_code
                .as_ref()
                .map_or("380", |c| c.as_str())
                .to_owned(),
            issued,
            received: issued,
            seller: Side::of(&invoice.seller),
            buyer: Side::of(&invoice.buyer),
            reason: None,
            comment: None,
            amounts: Vec::new(),
            platform: String::new(),
            id: None,
            at: None,
            on,
        }
    }

    /// 212 Encaissée: the seller collected the whole invoice on `on`, VAT included, per rate.
    ///
    /// # Errors
    ///
    /// `FX-STATUS-AMOUNT` for an invoice not in euros, whose payment in euros only the bank
    /// statement knows: give it with [`collected_amounts`](Self::collected_amounts).
    pub fn collected(invoice: &en16931::Invoice, on: Date) -> Result<Self, Error> {
        if invoice
            .currency
            .as_ref()
            .is_some_and(|c| c.as_str() != "EUR")
        {
            return Err(status_error(
                "FX-STATUS-AMOUNT",
                "la facture n'est pas en euros : donnez les montants encaissés en euros avec Status::collected_amounts.",
            ));
        }
        let amounts: Vec<(Decimal, Decimal)> = invoice
            .vat_breakdown
            .iter()
            .map(|row| {
                (
                    row.rate.map_or(Decimal::ZERO, Percentage::into_decimal),
                    row.taxable_amount.into_decimal() + row.tax_amount.into_decimal(),
                )
            })
            .collect();
        Self::collected_amounts(invoice, on, &amounts)
    }

    /// 212 Encaissée for a part of the invoice: the amount collected at each rate, in euros, VAT
    /// included; negative for a refund. Each payment is its own status.
    ///
    /// # Errors
    ///
    /// `FX-STATUS-AMOUNT` when no amount is given, or one is zero.
    pub fn collected_amounts(
        invoice: &en16931::Invoice,
        on: Date,
        amounts: &[(Decimal, Decimal)],
    ) -> Result<Self, Error> {
        if amounts.is_empty() || amounts.iter().any(|(_, amount)| amount.is_zero()) {
            return Err(status_error(
                "FX-STATUS-AMOUNT",
                "un encaissement se déclare avec un montant non nul à chaque taux.",
            ));
        }
        let mut status = Self::new(&COLLECTED, invoice, on);
        status.amounts = amounts
            .iter()
            .map(|&(rate, amount)| ("MEN", rate, amount))
            .collect();
        Ok(status)
    }

    /// 210 Refusée: the buyer refuses the whole invoice, for `reason` (such as `TX_TVA_ERR`,
    /// `MONTANTTOTAL_ERR`, `DOUBLON`, `DEST_ERR`, `CMD_ERR`…), explained in `comment`.
    #[must_use]
    pub fn refused(
        invoice: &en16931::Invoice,
        on: Date,
        reason: impl Into<String>,
        comment: impl Into<String>,
    ) -> Self {
        Self::with_reason(&REFUSED, invoice, on, reason, comment)
    }

    /// 204 Prise en charge: the buyer acknowledges receipt.
    #[must_use]
    pub fn taken_over(invoice: &en16931::Invoice, on: Date) -> Self {
        Self::new(&TAKEN_OVER, invoice, on)
    }

    /// 205 Approuvée: the buyer accepts the whole invoice.
    #[must_use]
    pub fn approved(invoice: &en16931::Invoice, on: Date) -> Self {
        Self::new(&APPROVED, invoice, on)
    }

    /// 206 Approuvée partiellement, for `reason` (such as `QTE_ERR`, `PU_ERR`, `LIVR_INCOMP`).
    #[must_use]
    pub fn partly_approved(
        invoice: &en16931::Invoice,
        on: Date,
        reason: impl Into<String>,
        comment: impl Into<String>,
    ) -> Self {
        Self::with_reason(&PARTLY_APPROVED, invoice, on, reason, comment)
    }

    /// 207 En litige, for `reason`.
    #[must_use]
    pub fn disputed(
        invoice: &en16931::Invoice,
        on: Date,
        reason: impl Into<String>,
        comment: impl Into<String>,
    ) -> Self {
        Self::with_reason(&DISPUTED, invoice, on, reason, comment)
    }

    /// 208 Suspendue: the buyer waits for something, such as supporting documents
    /// (`JUSTIF_ABS`).
    #[must_use]
    pub fn suspended(
        invoice: &en16931::Invoice,
        on: Date,
        reason: impl Into<String>,
        comment: impl Into<String>,
    ) -> Self {
        Self::with_reason(&SUSPENDED, invoice, on, reason, comment)
    }

    /// 209 Complétée: the seller supplied what a suspension asked for.
    #[must_use]
    pub fn completed(invoice: &en16931::Invoice, on: Date) -> Self {
        Self::new(&COMPLETED, invoice, on)
    }

    /// 211 Paiement transmis: the buyer paid; the amounts paid per rate, when given, are `MPA`.
    #[must_use]
    pub fn payment_sent(
        invoice: &en16931::Invoice,
        on: Date,
        amounts: &[(Decimal, Decimal)],
    ) -> Self {
        let mut status = Self::new(&PAYMENT_SENT, invoice, on);
        status.amounts = amounts
            .iter()
            .map(|&(rate, amount)| ("MPA", rate, amount))
            .collect();
        status
    }

    fn with_reason(
        kind: &'static Kind,
        invoice: &en16931::Invoice,
        on: Date,
        reason: impl Into<String>,
        comment: impl Into<String>,
    ) -> Self {
        let mut status = Self::new(kind, invoice, on);
        status.reason = Some(reason.into().trim().to_ascii_uppercase());
        status.comment = Some(comment.into());
        status
    }

    /// The registration number of the platform that sends it (four characters,
    /// `FACTURX_PLATFORM_ID`).
    #[must_use]
    pub fn platform(mut self, id: impl Into<String>) -> Self {
        id.into().trim().clone_into(&mut self.platform);
        self
    }

    /// When the invoice was received, by default the day it was issued.
    #[must_use]
    pub fn received_on(mut self, date: Date) -> Self {
        self.received = date;
        self
    }

    /// The message's id, 50 characters at most: by default the status, the invoice number and
    /// the time it is made.
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// When the message is made, as a date and seconds since midnight; now, by default.
    #[must_use]
    pub fn created_at(mut self, date: Date, seconds: u32) -> Self {
        self.at = Some((date, seconds.min(86_399)));
        self
    }

    /// The status code: 212, 210…
    #[must_use]
    pub fn code(&self) -> u16 {
        self.kind.code
    }

    /// Whether the platform transmits it to the administration: 210 and 212.
    #[must_use]
    pub fn is_mandatory(&self) -> bool {
        matches!(self.kind.code, 210 | 212)
    }

    fn check(&self) -> Result<(), Error> {
        let label = self.kind.label;
        if self.platform.chars().count() != 4 {
            return Err(status_error(
                "FX-STATUS-PLATFORM",
                &format!(
                    "« {} » n'est pas un numéro d'immatriculation de plateforme agréée : il a 4 caractères (FACTURX_PLATFORM_ID, ou .platform(..)).",
                    self.platform
                ),
            ));
        }
        if self.seller.siren.is_none() {
            return Err(status_error(
                "FX-STATUS-PARTY",
                &format!(
                    "la facture {} ne porte pas le SIREN de son vendeur.",
                    self.number
                ),
            ));
        }
        let (author, recipient) = self.sides();
        if author.siren.is_none() || recipient.siren.is_none() {
            return Err(status_error(
                "FX-STATUS-PARTY",
                &format!(
                    "le statut « {label} » se déclare entre deux entreprises françaises identifiées par leur SIREN."
                ),
            ));
        }
        if recipient.address.is_none() {
            return Err(status_error(
                "FX-STATUS-ADDRESS",
                &format!(
                    "la facture {} ne porte pas l'adresse électronique de {} (BT-34 / BT-49), où le statut lui parvient.",
                    self.number, recipient.name
                ),
            ));
        }
        if !self.kind.reasons.is_empty() {
            let reason = self.reason.as_deref().unwrap_or_default();
            if !self.kind.reasons.contains(&reason) {
                return Err(status_error(
                    "FX-STATUS-REASON",
                    &format!(
                        "« {reason} » n'est pas un motif du statut « {label} » : {}.",
                        self.kind.reasons.join(", ")
                    ),
                ));
            }
            if self.comment.as_deref().is_none_or(is_blank) {
                return Err(status_error(
                    "FX-STATUS-REASON",
                    &format!("le statut « {label} » s'explique par un commentaire."),
                ));
            }
        }
        for &(_, rate, _) in &self.amounts {
            if !crate::ereporting::is_known_rate(rate) {
                return Err(status_error(
                    "FX-STATUS-AMOUNT",
                    &format!("le taux de {rate} % n'existe pas en France."),
                ));
            }
        }
        Ok(())
    }

    /// The party that sets the status, and the one it goes to.
    fn sides(&self) -> (&Side, &Side) {
        match self.kind.author {
            Author::Seller => (&self.seller, &self.buyer),
            Author::Buyer => (&self.buyer, &self.seller),
        }
    }

    /// The status as CDAR XML (D22B).
    ///
    /// # Errors
    ///
    /// `FX-STATUS-PLATFORM`, `FX-STATUS-PARTY`, `FX-STATUS-ADDRESS`, `FX-STATUS-REASON` or
    /// `FX-STATUS-AMOUNT` when a required element is missing or not allowed.
    pub fn xml(&self) -> Result<String, Error> {
        self.check()?;
        let (date, seconds) = match self.at {
            Some(at) => at,
            None => now()?,
        };
        let created = format!(
            "{}{:02}{:02}{:02}",
            compact(date),
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        );
        let id = self.id.clone().unwrap_or_else(|| {
            let mut id = format!("CDV-{}-{}-{created}", self.kind.code, self.number);
            id.truncate(50);
            id
        });
        let (author, recipient) = self.sides();
        let (author_role, recipient_role) = match self.kind.author {
            Author::Seller => ("SE", "BY"),
            Author::Buyer => ("BY", "SE"),
        };
        let mut xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rsm:CrossDomainAcknowledgementAndResponse xmlns:rsm=\"urn:un:unece:uncefact:data:standard:CrossDomainAcknowledgementAndResponse:100\" xmlns:ram=\"urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100\" xmlns:qdt=\"urn:un:unece:uncefact:data:standard:QualifiedDataType:100\" xmlns:udt=\"urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100\">\n  <rsm:ExchangedDocumentContext>\n    <ram:BusinessProcessSpecifiedDocumentContextParameter>\n      <ram:ID>REGULATED</ram:ID>\n    </ram:BusinessProcessSpecifiedDocumentContextParameter>\n    <ram:GuidelineSpecifiedDocumentContextParameter>\n      <ram:ID>urn.cpro.gouv.fr:1p0:CDV:invoice</ram:ID>\n    </ram:GuidelineSpecifiedDocumentContextParameter>\n  </rsm:ExchangedDocumentContext>\n",
        );
        let _ = write!(
            xml,
            "  <rsm:ExchangedDocument>\n    <ram:ID>{}</ram:ID>\n    <ram:Name>{}</ram:Name>\n    <ram:IssueDateTime>\n      <udt:DateTimeString format=\"204\">{created}</udt:DateTimeString>\n    </ram:IssueDateTime>\n    <ram:SenderTradeParty>\n      <ram:GlobalID schemeID=\"0238\">{}</ram:GlobalID>\n      <ram:RoleCode>WK</ram:RoleCode>\n    </ram:SenderTradeParty>\n",
            escape(&id),
            self.kind.label,
            escape(&self.platform)
        );
        let party = |xml: &mut String, tag: &str, side: &Side, role: &str, address: bool| {
            let _ = write!(
                xml,
                "    <ram:{tag}>\n      <ram:GlobalID schemeID=\"0002\">{}</ram:GlobalID>\n      <ram:Name>{}</ram:Name>\n      <ram:RoleCode>{role}</ram:RoleCode>\n",
                side.siren.as_deref().unwrap_or_default(),
                escape(&side.name),
            );
            if let (true, Some((scheme, uri))) = (address, &side.address) {
                let _ = write!(
                    xml,
                    "      <ram:URIUniversalCommunication>\n        <ram:URIID schemeID=\"{}\">{}</ram:URIID>\n      </ram:URIUniversalCommunication>\n",
                    escape(scheme),
                    escape(uri)
                );
            }
            let _ = writeln!(xml, "    </ram:{tag}>");
        };
        party(&mut xml, "IssuerTradeParty", author, author_role, false);
        party(
            &mut xml,
            "RecipientTradeParty",
            recipient,
            recipient_role,
            true,
        );
        let _ = write!(
            xml,
            "  </rsm:ExchangedDocument>\n  <rsm:AcknowledgementDocument>\n    <ram:MultipleReferencesIndicator>\n      <udt:Indicator>false</udt:Indicator>\n    </ram:MultipleReferencesIndicator>\n    <ram:TypeCode>23</ram:TypeCode>\n    <ram:IssueDateTime>\n      <udt:DateTimeString format=\"204\">{}000000</udt:DateTimeString>\n    </ram:IssueDateTime>\n    <ram:ReferenceReferencedDocument>\n      <ram:IssuerAssignedID>{}</ram:IssuerAssignedID>\n      <ram:TypeCode>{}</ram:TypeCode>\n      <ram:ReceiptDateTime>\n        <udt:DateTimeString format=\"204\">{}000000</udt:DateTimeString>\n      </ram:ReceiptDateTime>\n      <ram:ReferenceTypeCode>urn.cpro.gouv.fr:1p0:CDV:einvoicingF2</ram:ReferenceTypeCode>\n      <ram:FormattedIssueDateTime>\n        <qdt:DateTimeString format=\"102\">{}</qdt:DateTimeString>\n      </ram:FormattedIssueDateTime>\n      <ram:ProcessConditionCode>{}</ram:ProcessConditionCode>\n      <ram:ProcessCondition>{}</ram:ProcessCondition>\n      <ram:IssuerTradeParty>\n        <ram:GlobalID schemeID=\"0002\">{}</ram:GlobalID>\n        <ram:RoleCode>SE</ram:RoleCode>\n      </ram:IssuerTradeParty>\n",
            compact(self.on),
            escape(&self.number),
            escape(&self.type_code),
            compact(self.received),
            compact(self.issued),
            self.kind.code,
            self.kind.label,
            self.seller.siren.as_deref().unwrap_or_default(),
        );
        if let Some(siren) = &self.buyer.siren {
            let _ = write!(
                xml,
                "      <ram:RecipientTradeParty>\n        <ram:GlobalID schemeID=\"0002\">{siren}</ram:GlobalID>\n        <ram:RoleCode>BY</ram:RoleCode>\n      </ram:RecipientTradeParty>\n"
            );
        }
        self.detail(&mut xml);
        xml.push_str(
            "    </ram:ReferenceReferencedDocument>\n  </rsm:AcknowledgementDocument>\n</rsm:CrossDomainAcknowledgementAndResponse>\n",
        );
        Ok(xml)
    }

    /// The status's detail: its reason, comment and amounts.
    fn detail(&self, xml: &mut String) {
        xml.push_str("      <ram:SpecifiedDocumentStatus>\n");
        if let Some(reason) = &self.reason {
            let _ = writeln!(
                xml,
                "        <ram:ReasonCode>{}</ram:ReasonCode>",
                escape(reason)
            );
        }
        xml.push_str("        <ram:SequenceNumeric>1</ram:SequenceNumeric>\n");
        if let Some(comment) = self.comment.as_deref().filter(|c| !is_blank(c)) {
            let _ = write!(
                xml,
                "        <ram:IncludedNote>\n          <ram:Content>{}</ram:Content>\n        </ram:IncludedNote>\n",
                escape(comment)
            );
        }
        for &(code, rate, amount) in &self.amounts {
            let _ = write!(
                xml,
                "        <ram:SpecifiedDocumentCharacteristic>\n          <ram:TypeCode>{code}</ram:TypeCode>\n          <ram:ValueAmount currencyID=\"EUR\">{:.2}</ram:ValueAmount>\n          <ram:ValuePercent>{:.2}</ram:ValuePercent>\n        </ram:SpecifiedDocumentCharacteristic>\n",
                amount.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero),
                rate.round_dp(2)
            );
        }
        xml.push_str("      </ram:SpecifiedDocumentStatus>\n");
    }
}

/// A life-cycle status received from the platform: about an invoice you sent (from its buyer, or
/// the platform's own, such as 213 « Rejetée ») or one you received.
///
/// ```
/// use facturx_laravel_rust::status::Received;
///
/// # let bytes = br#"<rsm:CrossDomainAcknowledgementAndResponse xmlns:rsm="x" xmlns:ram="y">
/// # <ram:IssuerTradeParty><ram:RoleCode>BY</ram:RoleCode></ram:IssuerTradeParty>
/// # <ram:ReferenceReferencedDocument><ram:IssuerAssignedID>F-2026-00042</ram:IssuerAssignedID>
/// # <ram:ProcessConditionCode>210</ram:ProcessConditionCode>
/// # <ram:SpecifiedDocumentStatus><ram:ReasonCode>TX_TVA_ERR</ram:ReasonCode>
/// # <ram:IncludedNote><ram:Content>Taux erron&#233;</ram:Content></ram:IncludedNote>
/// # </ram:SpecifiedDocumentStatus></ram:ReferenceReferencedDocument>
/// # </rsm:CrossDomainAcknowledgementAndResponse>"#;
/// let status = Received::read(bytes)?; // a CDAR the platform delivered
/// assert_eq!(status.invoice_number, "F-2026-00042");
/// assert_eq!(status.code, 210);
/// assert!(status.is_refusal());
/// assert_eq!(status.reason_code.as_deref(), Some("TX_TVA_ERR"));
/// # Ok::<(), facturx_laravel_rust::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Received {
    /// The number of the invoice it is about.
    pub invoice_number: String,
    /// 200 Déposée, 210 Refusée, 212 Encaissée, 213 Rejetée…
    pub code: u16,
    /// Its label, such as « Refusée », when the message gives one.
    pub label: Option<String>,
    /// Who set it: `SE` the seller, `BY` the buyer, `WK` a platform.
    pub author_role: Option<String>,
    /// The reason of a refusal, a rejection or a dispute, such as `TX_TVA_ERR` or
    /// `REJ_SEMAN`.
    pub reason_code: Option<String>,
    /// The comment: why it was refused, or which rule a rejected invoice broke.
    pub comment: Option<String>,
}

impl Received {
    /// Reads a CDAR life-cycle status.
    ///
    /// # Errors
    ///
    /// `FX-STATUS-READ` when it is not a CDAR, or names no invoice or no status code.
    pub fn read(xml: &[u8]) -> Result<Self, Error> {
        let text = String::from_utf8_lossy(xml);
        let refusal = |why: &str| status_error("FX-STATUS-READ", why);
        if !text.contains("CrossDomainAcknowledgementAndResponse") {
            return Err(refusal("le document n'est pas un statut CDAR."));
        }
        // The invoice and its status are inside the referenced document; who set it is the
        // message's issuer, before it.
        let referenced = text
            .find("ReferenceReferencedDocument")
            .map_or(text.as_ref(), |at| &text[at..]);
        let header = &text[..text.len() - referenced.len()];
        let invoice_number = element(referenced, "IssuerAssignedID")
            .ok_or_else(|| refusal("le statut ne nomme pas la facture (IssuerAssignedID)."))?;
        let code = element(referenced, "ProcessConditionCode")
            .and_then(|code| code.parse().ok())
            .ok_or_else(|| refusal("le statut n'a pas de code (ProcessConditionCode)."))?;
        let issuer = header
            .find("IssuerTradeParty")
            .map_or("", |at| &header[at..]);
        Ok(Self {
            invoice_number,
            code,
            label: element(referenced, "ProcessCondition"),
            author_role: element(issuer, "RoleCode"),
            reason_code: element(referenced, "ReasonCode"),
            comment: element(referenced, "Content"),
        })
    }

    /// 210 Refusée: the buyer refuses the invoice.
    #[must_use]
    pub fn is_refusal(&self) -> bool {
        self.code == 210
    }

    /// 213 Rejetée: a platform rejected the invoice; [`comment`](Self::comment) names the rule.
    #[must_use]
    pub fn is_rejection(&self) -> bool {
        self.code == 213
    }

    /// 212 Encaissée: the seller collected the invoice.
    #[must_use]
    pub fn is_collection(&self) -> bool {
        self.code == 212
    }
}

/// The text of the first element named `name`, whatever its namespace prefix, entities decoded.
fn element(xml: &str, name: &str) -> Option<String> {
    let mut rest = xml;
    loop {
        let open = rest.find('<')?;
        rest = &rest[open + 1..];
        let tag_end = rest.find('>')?;
        let tag = &rest[..tag_end];
        let tag_name = tag.split_whitespace().next().unwrap_or_default();
        let local = tag_name.rsplit(':').next().unwrap_or(tag_name);
        if local == name && !tag.ends_with('/') {
            let body = &rest[tag_end + 1..];
            let text = &body[..body.find('<')?];
            let text = decode(text).trim().to_owned();
            return (!text.is_empty()).then_some(text);
        }
        rest = &rest[tag_end..];
    }
}

/// XML entities: the five named ones and numeric references.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let entity = &rest[at + 1..];
        let Some(end) = entity.find(';') else {
            out.push_str(&rest[at..]);
            return out;
        };
        let decoded = match &entity[..end] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            numeric => numeric
                .strip_prefix("#x")
                .or_else(|| numeric.strip_prefix("#X"))
                .map(|hex| u32::from_str_radix(hex, 16))
                .or_else(|| numeric.strip_prefix('#').map(str::parse))
                .and_then(Result::ok)
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => out.push(c),
            None => out.push_str(&rest[at..=at + end + 1]),
        }
        rest = &entity[end + 1..];
    }
    out.push_str(rest);
    out
}

fn status_error(code: &str, why: &str) -> Error {
    Error::Report(format!("[{code}] Statut de facture : {why}"))
}

fn compact(date: Date) -> String {
    format!("{:04}{:02}{:02}", date.year(), date.month(), date.day())
}
