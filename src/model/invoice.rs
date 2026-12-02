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
    #[serde(default)]
    pub nature: Nature,
    /// The issue date plus the configured payment days when absent. On an invoice paid in full,
    /// the date it was paid; the issue date when absent.
    #[serde(default)]
    pub due_date: Option<Date>,
    /// The customer's purchase order number.
    #[serde(default)]
    pub purchase_order: Option<String>,
    /// The customer's own reference for the invoice (BT-10).
    #[serde(default)]
    pub buyer_reference: Option<String>,
    /// The date of the sale or service, and the delivery address when it differs from billing.
    #[serde(default)]
    pub delivery: Option<Delivery>,
    /// Why lines at 0 % carry no VAT, outside the franchise.
    #[serde(default)]
    pub exemption: Option<Exemption>,
    /// An amount already paid, deducted from the amount due.
    #[serde(default, deserialize_with = "crate::decimal::deserialize_option")]
    pub paid: Option<Decimal>,
    #[serde(default)]
    pub kind: Kind,
    /// On a credit note, the invoice it corrects.
    #[serde(default)]
    pub corrects: Option<Corrects>,
    /// Discounts on the whole invoice, after the line discounts.
    #[serde(default)]
    pub discounts: Vec<Discount>,
    /// Deposit invoices already paid, deducted from the amount due.
    #[serde(default)]
    pub deposits: Vec<DepositPaid>,
    /// Free notes printed on the invoice and carried in the XML.
    #[serde(default)]
    pub notes: Vec<String>,
    /// ISO 4217 code; `EUR` by default.
    #[serde(default = "euro")]
    pub currency: String,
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
            nature: Nature::default(),
            due_date: None,
            purchase_order: None,
            buyer_reference: None,
            delivery: None,
            exemption: None,
            paid: None,
            kind: Kind::Invoice,
            corrects: None,
            discounts: Vec::new(),
            deposits: Vec::new(),
            notes: Vec::new(),
            currency: euro(),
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

    /// Adds a line.
    #[must_use]
    pub fn line(mut self, line: Line) -> Self {
        self.lines.push(line);
        self
    }

    /// Sets the nature of the operations.
    #[must_use]
    pub fn nature(mut self, nature: Nature) -> Self {
        self.nature = nature;
        self
    }

    /// Sets the due date.
    #[must_use]
    pub fn due(mut self, date: Date) -> Self {
        self.due_date = Some(date);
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

    /// Sets the ISO 4217 currency code, `EUR` by default.
    #[must_use]
    pub fn currency(mut self, currency: impl Into<String>) -> Self {
        self.currency = currency.into();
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

    /// Deducts a deposit invoice already paid, and names it on the invoice.
    ///
    /// `amount` is what the customer paid, VAT included. A deposit invoice of 500 € excluding VAT
    /// is 600 € with 20 % VAT, so the final invoice of 1 500 € excluding VAT (1 800 € with VAT)
    /// deducts 600 and asks for 1 200:
    ///
    /// ```ignore
    /// let invoice = Invoice::new("F-2026-00042", date, customer)
    ///     .line(Line::new("Accompagnement", dec!(1), dec!(1500), dec!(20)))
    ///     .deducts_deposit("FA-2026-00001", Some(deposit_date), dec!(600));
    /// // amount due: 1 800 - 600 = 1 200
    /// ```
    #[must_use]
    pub fn deducts_deposit(
        mut self,
        number: impl Into<String>,
        date: Option<Date>,
        amount: Decimal,
    ) -> Self {
        self.deposits.push(DepositPaid {
            number: number.into(),
            date,
            amount,
        });
        self
    }

    /// Everything already paid: [`paid`](Self::paid) and the deposits. A sum too large to hold
    /// stays at the largest decimal, which no invoice total reaches.
    #[must_use]
    pub fn total_paid(&self) -> Option<Decimal> {
        self.paid
            .into_iter()
            .chain(self.deposits.iter().map(|d| d.amount))
            .reduce(Decimal::saturating_add)
    }

    /// Adds a free note.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// Whether this is a credit note.
    #[must_use]
    pub fn is_credit_note(&self) -> bool {
        self.kind == Kind::CreditNote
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
        ] {
            tidy(field);
        }
        if let Some(address) = self.delivery.as_mut().and_then(|d| d.address.as_mut()) {
            tidy(&mut address.line2);
        }
        if let Some(exemption) = &mut self.exemption {
            exemption.category = exemption.category.trim().to_uppercase();
            tidy(&mut exemption.code);
        }
        self.notes.retain(|note| !is_blank(note));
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
}

impl Kind {
    /// The UNTDID 1001 document type code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Invoice => "380",
            Self::CreditNote => "381",
            Self::Deposit => "386",
        }
    }

    /// The title printed on the document.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Invoice => "Facture",
            Self::CreditNote => "Avoir",
            Self::Deposit => "Facture d'acompte",
        }
    }

    /// The document as a sentence names it: `la facture`, `l'avoir`, `la facture d'acompte`.
    #[cfg(feature = "pdf")]
    pub(crate) const fn attached_phrase(self) -> &'static str {
        match self {
            Self::Invoice => "la facture",
            Self::CreditNote => "l'avoir",
            Self::Deposit => "la facture d'acompte",
        }
    }
}

/// What the invoice is for: a mandatory mention since the e-invoicing reform.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs, reason = "the variants name the nature")]
#[non_exhaustive]
pub enum Nature {
    Goods,
    #[default]
    Services,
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

    /// Reverse charge: the customer accounts for the VAT.
    #[must_use]
    pub fn reverse_charge() -> Self {
        Self {
            category: "AE".to_owned(),
            reason: "Autoliquidation".to_owned(),
            code: Some("VATEX-FR-AE".to_owned()),
        }
    }

    /// An intra-community supply of goods to a business in another EU country.
    #[must_use]
    pub fn intra_community() -> Self {
        Self {
            category: "K".to_owned(),
            reason: "Exonération de TVA, article 262 ter, I du code général des impôts".to_owned(),
            code: Some("VATEX-EU-IC".to_owned()),
        }
    }

    /// An export outside the EU.
    #[must_use]
    pub fn export() -> Self {
        Self {
            category: "G".to_owned(),
            reason: "Exonération de TVA, article 262 I du code général des impôts".to_owned(),
            code: Some("VATEX-EU-G".to_owned()),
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
    #[serde(default)]
    pub date: Option<Date>,
}

/// The invoice a credit note cancels or corrects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs, reason = "that invoice's number and date")]
pub struct Corrects {
    pub number: String,
    #[serde(default)]
    pub date: Option<Date>,
}

/// A deposit invoice already paid, deducted from the final invoice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepositPaid {
    /// The deposit invoice's number.
    pub number: String,
    /// Its date.
    #[serde(default)]
    pub date: Option<Date>,
    /// The amount paid on it, including VAT.
    #[serde(deserialize_with = "crate::decimal::deserialize")]
    pub amount: Decimal,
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
    fn what_was_paid_adds_the_deposits_to_the_amount_paid() {
        let invoice = Invoice::new(
            "F-1",
            Date::new(2026, 12, 2).unwrap(),
            Customer::person("Jeanne Martin", Address::new("1 rue", "69003", "Lyon")),
        );
        assert_eq!(invoice.total_paid(), None);

        let invoice = invoice
            .paid(dec!(100))
            .deducts_deposit("FA-1", None, dec!(50.5));
        assert_eq!(invoice.total_paid(), Some(dec!(150.5)));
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
        assert_eq!(invoice.nature, Nature::Services);
        assert_eq!(invoice.customer.address.country, "FR");
        assert_eq!(invoice.lines[0].unit, "C62");
        assert_eq!(invoice.lines[1].unit_price, dec!(80.5));
    }
}
