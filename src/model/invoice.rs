use en16931::Date;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::tidy;
use super::{Address, Customer, Discount, Line};
use crate::identifiers::is_blank;

/// An invoice, a credit note or a deposit invoice, to issue.
///
/// ```
/// use facturx_laravel_rust::{Address, Customer, Invoice, Line};
/// use facturx_laravel_rust::en16931::Date;
/// use rust_decimal::dec;
///
/// let invoice = Invoice::new(
///     "F-2026-00042",
///     Date::new(2026, 12, 2)?,
///     Customer::business("Globex SAS", "111111118", Address::new("1 rue de la Paix", "75002", "Paris")),
/// )
/// .line(Line::new("Accompagnement, décembre", dec!(1), dec!(1500), dec!(20)));
/// # Ok::<(), facturx_laravel_rust::en16931::ParseDateError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs, reason = "the fields that need a word have one")]
pub struct Invoice {
    /// Unique and sequential.
    pub number: String,
    pub issue_date: Date,
    /// Who pays.
    pub customer: Customer,
    pub lines: Vec<Line>,
    /// Goods, services or both: a mandatory mention, which also sets the billing framework. No
    /// default: an invoice without it is refused (`FX-NATURE`).
    #[serde(default)]
    pub nature: Option<Nature>,
    /// The issue date plus the configured payment days when absent. On an invoice paid in full,
    /// the date it was paid, which must then be given.
    #[serde(default, deserialize_with = "crate::date::deserialize_option")]
    pub due_date: Option<Date>,
    /// A payment term longer than 60 days, or 45 days end of month, that a sector derogation
    /// allows (Code de commerce, art. L441-11) and the contract states.
    #[serde(default)]
    pub derogatory_payment_term: bool,
    /// The customer's purchase order number.
    #[serde(default)]
    pub purchase_order: Option<String>,
    /// The customer's own reference for the invoice (BT-10).
    #[serde(default)]
    pub buyer_reference: Option<String>,
    /// The contract the invoice is issued under, a subscription for instance (BT-12).
    #[serde(default)]
    pub contract: Option<String>,
    /// The period the invoice covers, a month of subscription for instance (BG-14).
    #[serde(default)]
    pub period: Option<Period>,
    /// How the customer pays: a SEPA transfer to `FACTURX_IBAN` when absent.
    #[serde(default)]
    pub payment: Option<Payment>,
    /// Self-billing: the customer issues the invoice in the name and on behalf of the seller,
    /// under a billing mandate.
    #[serde(default)]
    pub self_billed: bool,
    /// The third party that issues the invoice in the name and on behalf of the seller, under a
    /// billing mandate: a marketplace, a distributor, an accountant.
    #[serde(default)]
    pub issued_by: Option<String>,
    /// The date of the sale or service, and the delivery address when it differs from billing.
    #[serde(default)]
    pub delivery: Option<Delivery>,
    /// Why lines at 0 % carry no VAT, outside the franchise.
    #[serde(default)]
    pub exemption: Option<Exemption>,
    /// An amount already paid, VAT included, deducted from the amount due. Never a deposit invoice:
    /// take those back with [`deducts_deposit`](Self::deducts_deposit).
    #[serde(default, deserialize_with = "crate::decimal::deserialize_option")]
    pub paid: Option<Decimal>,
    /// The early-payment discount conditions, printed after `Escompte pour paiement anticipé :`;
    /// the configured ones when absent.
    #[serde(default)]
    pub early_payment_discount: Option<String>,
    #[serde(default)]
    pub kind: Kind,
    /// On a credit note, the invoice it corrects.
    #[serde(default)]
    pub corrects: Option<Corrects>,
    /// Discounts on the whole invoice, after the line discounts.
    #[serde(default)]
    pub discounts: Vec<Discount>,
    /// Deposit invoices taken back on this final invoice, one entry per VAT rate.
    #[serde(default)]
    pub deposits: Vec<DepositPaid>,
    /// Free notes printed on the invoice and carried in the XML.
    #[serde(default)]
    pub notes: Vec<String>,
    /// Notes with a subject code, printed and carried in the XML.
    #[serde(default)]
    pub coded_notes: Vec<CodedNote>,
    /// ISO 4217 code; `EUR` by default.
    #[serde(default = "euro")]
    pub currency: String,
    /// For an invoice in another currency: units of that currency for one euro, the last rate the
    /// European Central Bank published on the day the VAT is due (CGI, art. 266, 1 bis). The VAT
    /// total is converted with it into euros (BT-111).
    #[serde(default, deserialize_with = "crate::decimal::deserialize_option")]
    pub exchange_rate: Option<Decimal>,
}

fn euro() -> String {
    "EUR".to_owned()
}

impl Invoice {
    /// An invoice with no lines yet.
    #[must_use]
    pub fn new(number: impl Into<String>, issue_date: Date, customer: Customer) -> Self {
        Self {
            number: number.into(),
            issue_date,
            customer,
            lines: Vec::new(),
            nature: None,
            due_date: None,
            derogatory_payment_term: false,
            purchase_order: None,
            buyer_reference: None,
            contract: None,
            period: None,
            payment: None,
            self_billed: false,
            issued_by: None,
            delivery: None,
            exemption: None,
            paid: None,
            early_payment_discount: None,
            kind: Kind::Invoice,
            corrects: None,
            discounts: Vec::new(),
            deposits: Vec::new(),
            notes: Vec::new(),
            coded_notes: Vec::new(),
            currency: euro(),
            exchange_rate: None,
        }
    }

    /// A deposit invoice (*facture d'acompte*): its lines describe what the deposit is for.
    #[must_use]
    pub fn deposit(number: impl Into<String>, issue_date: Date, customer: Customer) -> Self {
        let mut deposit = Self::new(number, issue_date, customer);
        deposit.kind = Kind::Deposit;
        deposit
    }

    /// A credit note correcting the invoice numbered `corrects`, issued on `corrects_date`: the
    /// French flow requires both (BR-FR-CO-05).
    #[must_use]
    pub fn credit_note(
        number: impl Into<String>,
        issue_date: Date,
        customer: Customer,
        corrects: impl Into<String>,
        corrects_date: Date,
    ) -> Self {
        let mut note = Self::new(number, issue_date, customer);
        note.kind = Kind::CreditNote;
        note.corrects = Some(Corrects {
            number: corrects.into(),
            date: Some(corrects_date),
        });
        note
    }

    /// A credit note correcting the deposit invoice numbered `corrects`, issued on
    /// `corrects_date` (type 503, XP Z12-014 annex A, case 20): the customer books it against the
    /// deposit, not as a credit note on a sale. Numbered in the credit-note series.
    #[must_use]
    pub fn deposit_credit_note(
        number: impl Into<String>,
        issue_date: Date,
        customer: Customer,
        corrects: impl Into<String>,
        corrects_date: Date,
    ) -> Self {
        let mut note = Self::credit_note(number, issue_date, customer, corrects, corrects_date);
        note.kind = Kind::DepositCreditNote;
        note
    }

    /// Adds a line.
    #[must_use]
    pub fn line(mut self, line: Line) -> Self {
        self.lines.push(line);
        self
    }

    /// Sets the nature of the operations: goods, services, or both when they are independent. An
    /// accessory good sold with a service (a part fitted during a repair) follows the service.
    #[must_use]
    pub fn nature(mut self, nature: Nature) -> Self {
        self.nature = Some(nature);
        self
    }

    /// Sets the early-payment discount conditions for this invoice, printed after
    /// `Escompte pour paiement anticipé :`, e.g. `2 % pour paiement sous 10 jours ; la taxe
    /// déductible est limitée au prix effectivement payé`.
    #[must_use]
    pub fn early_payment_discount(mut self, conditions: impl Into<String>) -> Self {
        self.early_payment_discount = Some(conditions.into());
        self
    }

    /// Sets the due date; on an invoice paid in full, the date it was paid.
    #[must_use]
    pub fn due(mut self, date: Date) -> Self {
        self.due_date = Some(date);
        self
    }

    /// Allows a due date past the legal term between businesses, 60 days or 45 days end of month,
    /// when a sector derogation provides for a longer one (Code de commerce, art. L441-11: sports
    /// articles, toys, farm machinery…) and the contract states it.
    #[must_use]
    pub fn derogatory_payment_term(mut self) -> Self {
        self.derogatory_payment_term = true;
        self
    }

    /// Sets the customer's purchase order number.
    #[must_use]
    pub fn purchase_order(mut self, number: impl Into<String>) -> Self {
        self.purchase_order = Some(number.into());
        self
    }

    /// Sets the customer's own reference for the invoice (BT-10).
    #[must_use]
    pub fn buyer_reference(mut self, reference: impl Into<String>) -> Self {
        self.buyer_reference = Some(reference.into());
        self
    }

    /// Sets the contract the invoice is issued under (BT-12), a subscription number for instance.
    #[must_use]
    pub fn contract(mut self, reference: impl Into<String>) -> Self {
        self.contract = Some(reference.into());
        self
    }

    /// Sets the period the invoice covers (BG-14), from `start` to `end` included: a month of
    /// subscription, a quarter of maintenance.
    #[must_use]
    pub fn period(mut self, start: Date, end: Date) -> Self {
        self.period = Some(Period { start, end });
        self
    }

    /// Sets how the customer pays: [`Payment::direct_debit`] or [`Payment::card`]. A SEPA transfer
    /// to `FACTURX_IBAN` by default.
    #[must_use]
    pub fn payment(mut self, payment: Payment) -> Self {
        self.payment = Some(payment);
        self
    }

    /// Self-billing (*autofacturation*): the customer issues this invoice in the seller's name,
    /// under a billing mandate signed before the first one. The service's seller is then the
    /// supplier, and the customer the company that issues it. The document takes the
    /// self-billed type codes (389, 261, 500) and states « Autofacturation ».
    #[must_use]
    pub fn self_billed(mut self) -> Self {
        self.self_billed = true;
        self
    }

    /// A third party issues this invoice in the seller's name and on its behalf, under a billing
    /// mandate: the invoice says « Facture établie par … au nom et pour le compte de … ».
    #[must_use]
    pub fn issued_by(mut self, third_party: impl Into<String>) -> Self {
        self.issued_by = Some(third_party.into());
        self
    }

    /// Sets the ISO 4217 currency code, `EUR` by default. An invoice in another currency also
    /// gives [`exchange_rate`](Self::exchange_rate).
    #[must_use]
    pub fn currency(mut self, currency: impl Into<String>) -> Self {
        self.currency = currency.into();
        self
    }

    /// For an invoice in another currency than the euro: the units of that currency for one euro,
    /// as the European Central Bank publishes its reference rates (`1.0823` for the US dollar), the
    /// last one published on the day the VAT is due (CGI, art. 266, 1 bis). The invoice then gives
    /// its VAT total in euros too (BT-6, BT-111), as the French flow requires (BR-FR-CO-12).
    #[must_use]
    pub fn exchange_rate(mut self, units_per_euro: Decimal) -> Self {
        self.exchange_rate = Some(units_per_euro);
        self
    }

    /// Sets the delivery address, when it differs from the billing address.
    #[must_use]
    pub fn delivered_to(mut self, address: Address) -> Self {
        self.delivery.get_or_insert_with(Delivery::default).address = Some(address);
        self
    }

    /// Sets the date of the sale or service; the invoice date when absent.
    #[must_use]
    pub fn delivered_on(mut self, date: Date) -> Self {
        self.delivery.get_or_insert_with(Delivery::default).date = Some(date);
        self
    }

    /// Sets the exemption for lines at 0 %.
    #[must_use]
    pub fn exemption(mut self, exemption: Exemption) -> Self {
        self.exemption = Some(exemption);
        self
    }

    /// Records an amount already paid.
    #[must_use]
    pub fn paid(mut self, amount: Decimal) -> Self {
        self.paid = Some(amount);
        self
    }

    /// Takes a discount off the whole invoice. A percentage applies to every VAT rate; a fixed
    /// amount needs the invoice to have a single rate. Discounts apply in the order they are
    /// added, each on the base the previous ones left.
    #[must_use]
    pub fn discount(mut self, discount: Discount) -> Self {
        self.discounts.push(discount);
        self
    }

    /// Takes back a deposit invoice on this final invoice: `net_amount` is what the deposit
    /// invoice charged at `vat_rate`, before VAT. Call it once per VAT rate of the deposit invoice.
    ///
    /// The deposit comes back as a line of quantity −1, so the VAT of this invoice is only the
    /// VAT still owed, and the VAT the administration pre-fills from it is right (XP Z12-014,
    /// annex A, cases 20 and 21). A deposit invoice of 500 € excluding VAT at 20 %, on a mission
    /// of 1 500 € excluding VAT:
    ///
    /// ```
    /// # use facturx_laravel_rust::{Address, Customer, Date, Invoice, Line, Nature};
    /// # use rust_decimal::dec;
    /// # let customer = Customer::business(
    /// #     "Globex SAS",
    /// #     "222222226",
    /// #     Address::new("5 avenue des Tilleuls", "75011", "Paris"),
    /// # );
    /// # let date = Date::new(2026, 12, 2).unwrap();
    /// # let deposit_date = Date::new(2026, 11, 15).unwrap();
    /// let invoice = Invoice::new("F-2026-00042", date, customer)
    ///     .nature(Nature::Services)
    ///     .line(Line::new("Mission de conseil", dec!(1), dec!(1500), dec!(20)))
    ///     .deducts_deposit("FA-2026-00001", deposit_date, dec!(500), dec!(20));
    /// // 1 000 € excluding VAT, 200 € of VAT, 1 200 € to pay
    /// ```
    #[must_use]
    pub fn deducts_deposit(
        mut self,
        number: impl Into<String>,
        date: Date,
        net_amount: Decimal,
        vat_rate: Decimal,
    ) -> Self {
        self.deposits.push(DepositPaid {
            number: number.into(),
            date,
            net_amount,
            vat_rate,
        });
        self
    }

    /// Adds a free note.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// Adds a note with its UNTDID 4451 subject code: `PAI` when a third party pays part of the
    /// invoice, `ABU` for a contractual reserve clause, a retention of payment. One note per code.
    /// The package writes `AAB`, `PMD`, `PMT` and `BAR` itself, and `PAI` from
    /// [`paid`](Self::paid) when no `PAI` note is given; a code outside the list is refused by the
    /// EN 16931 validation.
    #[must_use]
    pub fn coded_note(mut self, subject: impl Into<String>, text: impl Into<String>) -> Self {
        self.coded_notes.push(CodedNote {
            subject: subject.into(),
            text: text.into(),
        });
        self
    }

    /// Whether this is a credit note, on a sale or on a deposit invoice.
    #[must_use]
    pub fn is_credit_note(&self) -> bool {
        self.kind.is_credit_note()
    }

    /// The nature of the operations, once [`FacturX::prepare`](crate::FacturX::prepare) has
    /// refused an invoice without one.
    pub(crate) fn operations(&self) -> Nature {
        self.nature.unwrap_or(Nature::Services)
    }

    /// Blank optional fields become absent, so that an empty form field is not taken for a value;
    /// the exemption category is normalised to upper case.
    pub(crate) fn tidy(&mut self) {
        for field in [
            &mut self.customer.siren,
            &mut self.customer.vat_number,
            &mut self.customer.email,
            &mut self.customer.electronic_address,
            &mut self.customer.address.line2,
            &mut self.purchase_order,
            &mut self.buyer_reference,
            &mut self.contract,
            &mut self.early_payment_discount,
        ] {
            tidy(field);
        }
        if let Some(Payment::Card { last_digits }) = &mut self.payment {
            tidy(last_digits);
        }
        if let Some(address) = self.delivery.as_mut().and_then(|d| d.address.as_mut()) {
            tidy(&mut address.line2);
        }
        if let Some(exemption) = &mut self.exemption {
            exemption.category = exemption.category.trim().to_uppercase();
            tidy(&mut exemption.code);
        }
        self.notes.retain(|note| !is_blank(note));
        self.coded_notes
            .retain(|note| !is_blank(&note.text) || !is_blank(&note.subject));
        for note in &mut self.coded_notes {
            note.subject = note.subject.trim().to_uppercase();
        }
        // A discount's reason is printed and carried in the XML, where an empty one is an error.
        let discounts = self
            .discounts
            .iter_mut()
            .chain(self.lines.iter_mut().filter_map(|l| l.discount.as_mut()));
        for discount in discounts {
            if is_blank(&discount.reason) {
                "Remise".clone_into(&mut discount.reason);
            }
        }
    }
}

/// What kind of document is issued.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Kind {
    /// An invoice (UNTDID 1001 code 380).
    #[default]
    Invoice,
    /// A credit note, an *avoir* (381).
    CreditNote,
    /// A deposit invoice, a *facture d'acompte* (386).
    Deposit,
    /// A credit note on a deposit invoice, an *avoir sur facture d'acompte* (503).
    DepositCreditNote,
}

impl Kind {
    /// The UNTDID 1001 document type code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Invoice => "380",
            Self::CreditNote => "381",
            Self::Deposit => "386",
            Self::DepositCreditNote => "503",
        }
    }

    /// The title printed on the document.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Invoice => "Facture",
            Self::CreditNote => "Avoir",
            Self::Deposit => "Facture d'acompte",
            Self::DepositCreditNote => "Avoir sur acompte",
        }
    }

    /// Whether the amount is owed to the customer.
    #[must_use]
    pub const fn is_credit_note(self) -> bool {
        matches!(self, Self::CreditNote | Self::DepositCreditNote)
    }

    /// The document as a sentence names it: `la facture`, `l'avoir`, `la facture d'acompte`.
    #[cfg(feature = "pdf")]
    pub(crate) const fn attached_phrase(self) -> &'static str {
        match self {
            Self::Invoice => "la facture",
            Self::CreditNote => "l'avoir",
            Self::Deposit => "la facture d'acompte",
            Self::DepositCreditNote => "l'avoir sur acompte",
        }
    }
}

/// What the invoice is for: a mandatory mention since the e-invoicing reform, and the first letter
/// of the billing framework (BT-23).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Nature {
    /// Deliveries of goods only.
    Goods,
    /// Services only, an accessory good included.
    Services,
    /// Goods and services that are independent operations.
    Mixed,
}

impl Nature {
    /// The mandatory mention.
    pub(crate) const fn mention(self) -> &'static str {
        match self {
            Self::Goods => "Nature des opérations : livraisons de biens",
            Self::Services => "Nature des opérations : prestations de services",
            Self::Mixed => "Nature des opérations : livraisons de biens et prestations de services",
        }
    }

    /// What the date of the sale or service is called on the document.
    pub(crate) const fn date_label(self) -> &'static str {
        match self {
            Self::Goods => "Livraison",
            Self::Services => "Prestation",
            Self::Mixed => "Livraison / prestation",
        }
    }

    /// The letter of the billing framework (BT-23): goods, services or mixed.
    pub(crate) const fn framework_letter(self) -> char {
        match self {
            Self::Goods => 'B',
            Self::Services => 'S',
            Self::Mixed => 'M',
        }
    }
}

const INTRA_COMMUNITY_CGI: &str =
    "Exonération de TVA, article 262 ter, I du code général des impôts";
const INTRA_COMMUNITY_CIBS: &str =
    "Exonération de TVA, article L. 213-12, 1° du code des impositions sur les biens et services";
const EXPORT_CGI: &str = "Exonération de TVA, article 262 I du code général des impôts";
const EXPORT_CIBS: &str =
    "Exonération de TVA, article L. 213-12, 2° du code des impositions sur les biens et services";

/// The day VAT moves from the CGI to the code des impositions sur les biens et services.
pub(crate) fn cibs_start() -> Date {
    Date::new(2027, 1, 1).expect("a valid date")
}

/// Why lines at 0 % carry no VAT, when the seller is not under the franchise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exemption {
    /// The EN 16931 VAT category, in any case: `AE` reverse charge, `K` intra-community supply,
    /// `G` export, `E` exempt, `O` outside the scope of VAT.
    pub category: String,
    /// The mention printed on the invoice and carried as BT-120.
    pub reason: String,
    /// The VATEX code carried as BT-121.
    #[serde(default)]
    pub code: Option<String>,
}

impl Exemption {
    /// The categories that state their reason in the XML (BT-120, BT-121).
    pub(crate) const CATEGORIES: [&str; 5] = ["E", "AE", "K", "G", "O"];

    /// Reverse charge in France: the French business customer accounts for the VAT (construction
    /// subcontracting, art. 283 of the CGI…).
    #[must_use]
    pub fn reverse_charge() -> Self {
        Self {
            category: "AE".to_owned(),
            reason: "Autoliquidation".to_owned(),
            code: Some("VATEX-FR-AE".to_owned()),
        }
    }

    /// Reverse charge on a service to a business in another EU country, which accounts for the
    /// VAT in its own country.
    #[must_use]
    pub fn eu_reverse_charge() -> Self {
        Self {
            category: "AE".to_owned(),
            reason: "Autoliquidation".to_owned(),
            code: Some("VATEX-EU-AE".to_owned()),
        }
    }

    /// An intra-community supply of goods to a business in another EU country. The mention cites
    /// the CGI on an invoice dated before 2027, the code des impositions sur les biens et services
    /// from 1 January 2027.
    #[must_use]
    pub fn intra_community() -> Self {
        Self {
            category: "K".to_owned(),
            reason: INTRA_COMMUNITY_CGI.to_owned(),
            code: Some("VATEX-EU-IC".to_owned()),
        }
    }

    /// An export of goods outside the EU. The mention cites the CGI on an invoice dated before
    /// 2027, the code des impositions sur les biens et services from 1 January 2027.
    #[must_use]
    pub fn export() -> Self {
        Self {
            category: "G".to_owned(),
            reason: EXPORT_CGI.to_owned(),
            code: Some("VATEX-EU-G".to_owned()),
        }
    }

    /// The mention of a built-in exemption as of `date`: VAT moves from the CGI to the code des
    /// impositions sur les biens et services on 1 January 2027 (ordonnance n° 2026-671), where
    /// article L. 213-12 exempts intra-European supplies (1°) and exports of goods (2°). A mention
    /// of your own is kept as written.
    pub(crate) fn reason_on(&self, date: Date) -> &str {
        if date < cibs_start() {
            return &self.reason;
        }
        match self.reason.as_str() {
            INTRA_COMMUNITY_CGI => INTRA_COMMUNITY_CIBS,
            EXPORT_CGI => EXPORT_CIBS,
            reason => reason,
        }
    }

    /// Any other exemption: a category and the mention. Add its VATEX code with
    /// [`code`](Self::code).
    #[must_use]
    pub fn new(category: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            category: category.into(),
            reason: reason.into(),
            code: None,
        }
    }

    /// Sets the VATEX code carried as BT-121.
    #[must_use]
    pub fn code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }
}

/// Where and when the goods were delivered.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs, reason = "plain delivery fields")]
pub struct Delivery {
    #[serde(default)]
    pub address: Option<Address>,
    #[serde(default, deserialize_with = "crate::date::deserialize_option")]
    pub date: Option<Date>,
}

/// The period an invoice covers (BG-14), both days included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs, reason = "the first and the last day")]
pub struct Period {
    pub start: Date,
    pub end: Date,
}

/// How the customer pays (BG-16). In JSON, `{"method": "transfer"}`,
/// `{"method": "direct_debit", "mandate": "…", "debtor_iban": "…"}` or
/// `{"method": "card", "last_digits": "4242"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum Payment {
    /// A SEPA credit transfer to the seller's account, `FACTURX_IBAN` (UNTDID 4461 code `58`).
    Transfer,
    /// A SEPA direct debit (code `59`) under the customer's mandate, from the customer's account,
    /// by the seller as creditor `FACTURX_SEPA_CREDITOR_ID`.
    DirectDebit {
        /// The mandate reference the customer signed (BT-89).
        mandate: String,
        /// The account debited (BT-91), printed masked.
        debtor_iban: String,
    },
    /// A bank card (code `48`): charged already on an invoice paid in full, or to be charged.
    Card {
        /// The last four digits of the card (BT-87), never its full number.
        #[serde(default)]
        last_digits: Option<String>,
    },
    /// Paid already through a payment intermediary, such as a marketplace, which collected it from
    /// the customer and pays the seller back: it is the invoice's payee (BG-10), and the
    /// invoice is paid in full (code `57`).
    Intermediary {
        /// Its name (BT-59).
        name: String,
        /// Its SIREN (BT-61), when it has one.
        #[serde(default)]
        siren: Option<String>,
    },
}

impl Payment {
    /// A SEPA direct debit under `mandate`, from the customer's `debtor_iban`.
    #[must_use]
    pub fn direct_debit(mandate: impl Into<String>, debtor_iban: impl Into<String>) -> Self {
        Self::DirectDebit {
            mandate: mandate.into(),
            debtor_iban: debtor_iban.into(),
        }
    }

    /// A bank card, its number unknown to the invoice.
    #[must_use]
    pub fn card() -> Self {
        Self::Card { last_digits: None }
    }

    /// A bank card ending with `last_digits`, its last four digits.
    #[must_use]
    pub fn card_ending(last_digits: impl Into<String>) -> Self {
        Self::Card {
            last_digits: Some(last_digits.into()),
        }
    }

    /// Paid already through `name`, a marketplace or another payment intermediary, which has
    /// the SIREN `siren` when it is a French company.
    #[must_use]
    pub fn intermediary(name: impl Into<String>, siren: Option<&str>) -> Self {
        Self::Intermediary {
            name: name.into(),
            siren: siren.map(str::to_owned),
        }
    }
}

/// The invoice a credit note cancels or corrects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs, reason = "that invoice's number and date")]
pub struct Corrects {
    pub number: String,
    #[serde(default, deserialize_with = "crate::date::deserialize_option")]
    pub date: Option<Date>,
}

/// A note with its UNTDID 4451 subject code (BT-21), printed and carried in the XML: `PAI` when a
/// third party pays part of the invoice, `ABU` for a contractual reserve clause, `TXD` for a tax
/// declaration…
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs, reason = "a subject code and a text")]
pub struct CodedNote {
    pub subject: String,
    pub text: String,
}

/// A deposit invoice taken back on the final invoice, at one VAT rate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepositPaid {
    /// The deposit invoice's number.
    pub number: String,
    /// Its date.
    pub date: Date,
    /// What it charged at this rate, before VAT.
    #[serde(deserialize_with = "crate::decimal::deserialize")]
    pub net_amount: Decimal,
    /// In percent, as on the deposit invoice.
    #[serde(deserialize_with = "crate::decimal::deserialize")]
    pub vat_rate: Decimal,
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::dec;

    #[test]
    fn blank_optional_fields_from_a_form_are_absent() {
        let mut invoice = Invoice::new(
            "F-1",
            Date::new(2026, 12, 2).unwrap(),
            Customer::person("Jeanne Martin", Address::new("1 rue", "69003", "Lyon")),
        )
        .purchase_order("  ");
        invoice.customer.siren = Some(String::new());

        invoice.tidy();

        assert_eq!(invoice.customer.siren, None);
        assert_eq!(invoice.purchase_order, None);
    }

    #[test]
    fn tidy_normalises_the_exemption_and_drops_blank_notes() {
        let mut invoice = Invoice::new(
            "F-1",
            Date::new(2026, 12, 2).unwrap(),
            Customer::person("Jeanne Martin", Address::new("1 rue", "69003", "Lyon")),
        )
        .exemption(Exemption::new(" ae ", "Autoliquidation").code("  "))
        .note("À régler par virement")
        .note("   ");

        invoice.tidy();

        let exemption = invoice.exemption.unwrap();
        assert_eq!(exemption.category, "AE");
        assert_eq!(exemption.code, None);
        assert_eq!(invoice.notes, ["À régler par virement"]);
    }

    #[test]
    fn an_unknown_field_is_refused_rather_than_ignored() {
        let error = serde_json::from_str::<Invoice>(
            r#"{
                "number": "F-1", "issue_date": "2026-12-02", "lines": [],
                "customer": {
                    "name": "Jeanne", "business": false,
                    "address": { "street": "1 rue", "post_code": "69003", "city": "Lyon" }
                },
                "deposit": [{ "number": "FA-1", "amount": 100 }]
            }"#,
        )
        .unwrap_err();

        assert!(
            error.to_string().contains("unknown field `deposit`"),
            "{error}"
        );
    }

    #[test]
    fn an_invoice_reads_from_json_with_its_defaults() {
        let invoice: Invoice = serde_json::from_str(
            r#"{
                "number": "F-1",
                "issue_date": "2026-12-02",
                "customer": {
                    "name": "Globex SAS",
                    "business": true,
                    "siren": "111111118",
                    "address": { "street": "1 rue de la Paix", "post_code": "75002", "city": "Paris" }
                },
                "lines": [
                    { "description": "Conseil", "quantity": "2", "unit_price": "450.00", "vat_rate": "20" },
                    { "description": "Déplacement", "quantity": 1, "unit_price": 80.5, "vat_rate": 20 }
                ]
            }"#,
        )
        .unwrap();

        assert_eq!(invoice.currency, "EUR");
        assert_eq!(invoice.nature, None, "no default: an invoice must say it");
        assert_eq!(invoice.customer.address.country, "FR");
        assert_eq!(invoice.lines[0].unit, "C62");
        assert_eq!(invoice.lines[1].unit_price, dec!(80.5));
    }
}
