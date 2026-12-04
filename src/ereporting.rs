//! E-reporting (flux 10): what the tax administration receives, through the *plateforme agréée*,
//! about the sales that e-invoicing does not carry. Sales to private persons (B2C), and sales and
//! purchases with businesses not established in France. Both come with the payments collected
//! when VAT is due on receipt (services).
//!
//! Its format is the `DGFiP`'s: external specifications v3.2, annex 6 (format) and annex 7 (rules),
//! checked by the FNFE-MPE rule set `fr-ctc-flux10`. A file is one of two reports:
//!
//! - [`TransactionsReport`]: international invoices one by one (block 10.1), and B2C sales
//!   summed per day, currency and category (block 10.3);
//! - [`PaymentsReport`]: payments of international invoices (block 10.2), and B2C payments
//!   summed per day and rate (block 10.4).
//!
//! The report goes to the platform as a flow of syntax `FRR`
//! ([`Document::with_syntax`](crate::platform::Document::with_syntax)).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use en16931::invoice::{Party, VatBreakdown};
use en16931::{Date, InvoiceAmount, Percentage};
use rust_decimal::{Decimal, RoundingStrategy};

use crate::error::Error;
use crate::french::{E_INVOICING_COUNTRIES, registered_siren};
use crate::identifiers::{is_blank, is_valid_siren, normalize};

/// The VAT rates the reports accept (annex 7, G1.24): France, Corsica and the overseas
/// departments.
const RATES: [Decimal; 15] = [
    Decimal::from_parts(0, 0, 0, false, 0),
    Decimal::from_parts(9, 0, 0, false, 1),
    Decimal::from_parts(105, 0, 0, false, 2),
    Decimal::from_parts(175, 0, 0, false, 2),
    Decimal::from_parts(21, 0, 0, false, 1),
    Decimal::from_parts(55, 0, 0, false, 1),
    Decimal::from_parts(7, 0, 0, false, 0),
    Decimal::from_parts(85, 0, 0, false, 1),
    Decimal::from_parts(92, 0, 0, false, 1),
    Decimal::from_parts(96, 0, 0, false, 1),
    Decimal::from_parts(10, 0, 0, false, 0),
    Decimal::from_parts(13, 0, 0, false, 0),
    Decimal::from_parts(196, 0, 0, false, 1),
    Decimal::from_parts(20, 0, 0, false, 0),
    Decimal::from_parts(206, 0, 0, false, 1),
];

/// The member states of the European Union other than France, by country code.
const EU_COUNTRIES: [&str; 26] = [
    "AT", "BE", "BG", "CY", "CZ", "DE", "DK", "EE", "ES", "FI", "GR", "HR", "HU", "IE", "IT", "LT",
    "LU", "LV", "MT", "NL", "PL", "PT", "RO", "SE", "SI", "SK",
];

/// The document types block 10.1 accepts (annex 7, G1.01).
const TYPE_CODES: [&str; 15] = [
    "261", "380", "381", "384", "386", "389", "393", "396", "471", "472", "473", "500", "501",
    "502", "503",
];

/// Who reports: the French taxable person, as seller or as buyer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declarant {
    siren: String,
    name: String,
    role: Role,
}

/// Whether the declarant reports its sales or its purchases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Role {
    /// Its sales (`SE`): B2C, and to businesses not established in France.
    Seller,
    /// Its purchases from businesses not established in France (`BY`).
    Buyer,
}

impl Declarant {
    /// A company that reports its sales.
    #[must_use]
    pub fn seller(siren: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            siren: normalize(&siren.into()),
            name: name.into(),
            role: Role::Seller,
        }
    }

    /// A company that reports its purchases from businesses not established in France.
    #[must_use]
    pub fn buyer(siren: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            role: Role::Buyer,
            ..Self::seller(siren, name)
        }
    }

    const fn role_code(&self) -> &'static str {
        match self.role {
            Role::Seller => "SE",
            Role::Buyer => "BY",
        }
    }
}

/// The *plateforme agréée* that transmits the report: its registration number (four
/// characters, `FACTURX_PLATFORM_ID`) and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sender {
    id: String,
    name: String,
}

impl Sender {
    #[allow(missing_docs, reason = "the platform's registration number and name")]
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into().trim().to_owned(),
            name: name.into(),
        }
    }
}

/// What every report starts with: who, for which period, and whether it replaces an earlier one.
#[derive(Debug, Clone)]
struct Header {
    id: Option<String>,
    corrective: bool,
    created_at: Option<(Date, u32)>,
    start: Date,
    end: Date,
    declarant: Declarant,
    sender: Sender,
}

impl Header {
    /// The report's id: the one given, or one made of the kind, SIREN and period, plus the
    /// creation time for a corrective report, which needs an id of its own.
    fn id(&self, kind: &str, created: &str) -> String {
        self.id.clone().unwrap_or_else(|| {
            let mut id = format!(
                "{kind}-{}-{}-{}",
                self.declarant.siren,
                compact(self.start),
                compact(self.end)
            );
            if self.corrective {
                let _ = write!(id, "-RE-{created}");
            }
            id
        })
    }

    fn created(&self) -> Result<String, Error> {
        let (date, seconds) = match self.created_at {
            Some(at) => at,
            None => now()?,
        };
        Ok(format!(
            "{}{:02}{:02}{:02}",
            compact(date),
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        ))
    }

    fn check(&self, id: &str, created: &str) -> Result<(), Error> {
        let declarant = &self.declarant;
        if !is_valid_siren(&declarant.siren) {
            return Err(report_error(
                "FX-REPORT-SIREN",
                &format!(
                    "le SIREN du déclarant « {} » n'est pas valide : 9 chiffres, clé de contrôle exacte.",
                    declarant.siren
                ),
            ));
        }
        if is_blank(&declarant.name) || is_blank(&self.sender.name) {
            return Err(report_error(
                "FX-REPORT-PARTY",
                "le déclarant et la plateforme doivent avoir un nom.",
            ));
        }
        if self.sender.id.chars().count() != 4 {
            return Err(report_error(
                "FX-REPORT-PLATFORM",
                &format!(
                    "« {} » n'est pas un numéro d'immatriculation de plateforme agréée : il a 4 caractères (FACTURX_PLATFORM_ID).",
                    self.sender.id
                ),
            ));
        }
        let allowed =
            |c: char| c.is_ascii_alphanumeric() || matches!(c, ' ' | '+' | '_' | '/' | '-');
        if id.is_empty()
            || id.chars().count() > 50
            || !id.chars().all(allowed)
            || id.starts_with(' ')
            || id.ends_with(' ')
            || id.contains("  ")
        {
            return Err(report_error(
                "FX-REPORT-ID",
                &format!(
                    "l'identifiant « {id} » ne convient pas : 50 caractères au plus, lettres, chiffres, espace et + _ / - seulement."
                ),
            ));
        }
        if self.end <= self.start {
            return Err(report_error(
                "FX-REPORT-PERIOD",
                "la fin de la période doit suivre son début (une période d'un seul jour n'existe pas).",
            ));
        }
        if created[..8] <= compact(self.end)[..] {
            return Err(report_error(
                "FX-REPORT-PERIOD",
                "un rapport se crée après la fin de sa période.",
            ));
        }
        Ok(())
    }

    fn write(&self, xml: &mut String, id: &str, created: &str) {
        let declarant = &self.declarant;
        let _ = write!(
            xml,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Report>\n  <ReportDocument>\n    <Id>{}</Id>\n    <IssueDateTime>\n      <DateTimeString>{created}</DateTimeString>\n    </IssueDateTime>\n    <TypeCode>{}</TypeCode>\n    <Sender>\n      <Id schemeId=\"0238\">{}</Id>\n      <Name>{}</Name>\n      <RoleCode>WK</RoleCode>\n    </Sender>\n    <Issuer>\n      <Id schemeId=\"0002\">{}</Id>\n      <Name>{}</Name>\n      <RoleCode>{}</RoleCode>\n    </Issuer>\n  </ReportDocument>\n",
            escape(id),
            if self.corrective { "RE" } else { "IN" },
            escape(&self.sender.id),
            escape(&self.sender.name),
            declarant.siren,
            escape(&declarant.name),
            declarant.role_code(),
        );
    }

    fn period(&self, xml: &mut String) {
        let _ = write!(
            xml,
            "    <ReportPeriod>\n      <StartDate>{}</StartDate>\n      <EndDate>{}</EndDate>\n    </ReportPeriod>\n",
            compact(self.start),
            compact(self.end)
        );
    }

    fn within(&self, date: Date, what: &str) -> Result<(), Error> {
        if date < self.start || date > self.end {
            return Err(report_error(
                "FX-REPORT-PERIOD",
                &format!(
                    "{what} du {} tombe hors de la période du rapport ({} – {}).",
                    iso(date),
                    iso(self.start),
                    iso(self.end)
                ),
            ));
        }
        Ok(())
    }
}

/// The category of a B2C sale (annex 7, G1.68).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Category {
    /// Goods subject to VAT (`TLB1`).
    Goods,
    /// Services subject to VAT (`TPS1`).
    Services,
    /// Sales not subject to VAT in France (`TNT1`): exports, intra-EU distance sales, exempt or
    /// out-of-scope sales, sales under the VAT franchise.
    NotSubjectToFrenchVat,
    /// Sales under a VAT-on-margin scheme (`TMA1`): the amounts are the margins.
    Margin,
}

impl Category {
    const fn code(self) -> &'static str {
        match self {
            Self::Goods => "TLB1",
            Self::Services => "TPS1",
            Self::NotSubjectToFrenchVat => "TNT1",
            Self::Margin => "TMA1",
        }
    }
}

/// The amounts of one rate in a day of B2C sales.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct RateTotal {
    taxable: Decimal,
    vat: Decimal,
}

/// A day of B2C sales in one currency and category.
#[derive(Debug, Clone, Default)]
struct Day {
    count: u64,
    rates: BTreeMap<Decimal, RateTotal>,
}

type DayKey = (Date, String, Category);

/// The transactions report: international invoices (10.1) and B2C sales per day (10.3).
///
/// ```
/// use facturx_laravel_rust::ereporting::{Category, Declarant, Sender, TransactionsReport};
/// use facturx_laravel_rust::Date;
/// use rust_decimal::dec;
///
/// let mut report = TransactionsReport::new(
///     Declarant::seller("123456782", "Exemple SAS"),
///     Sender::new("0042", "Plateforme Exemple"),
///     Date::new(2026, 11, 1)?,
///     Date::new(2026, 11, 10)?,
/// );
/// report.day_total(Date::new(2026, 11, 2)?, "EUR", Category::Goods, dec!(20), dec!(500), dec!(100))?;
/// let xml = report.created_at(Date::new(2026, 11, 11)?, 9 * 3600).xml()?;
/// assert!(xml.contains("<CategoryCode>TLB1</CategoryCode>"));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone)]
pub struct TransactionsReport {
    header: Header,
    invoices: Vec<String>,
    days: BTreeMap<DayKey, Day>,
}

impl TransactionsReport {
    /// An initial report of `declarant`'s transactions from `start` to `end`, both included.
    #[must_use]
    pub fn new(declarant: Declarant, sender: Sender, start: Date, end: Date) -> Self {
        Self {
            header: Header {
                id: None,
                corrective: false,
                created_at: None,
                start,
                end,
                declarant,
                sender,
            },
            invoices: Vec::new(),
            days: BTreeMap::new(),
        }
    }

    /// Replaces everything reported for the period (`RE`): the report must then hold all of it.
    #[must_use]
    pub fn corrective(mut self) -> Self {
        self.header.corrective = true;
        self
    }

    /// The report's id, unique for the declarant and the period: by default
    /// `TRX-<SIREN>-<start>-<end>`, followed by `-RE-<creation>` for a corrective report.
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.header.id = Some(id.into());
        self
    }

    /// When the report is made, as a date and seconds since midnight; now, by default.
    #[must_use]
    pub fn created_at(mut self, date: Date, seconds: u32) -> Self {
        self.header.created_at = Some((date, seconds.min(86_399)));
        self
    }

    /// Adds an invoice: an international one to block 10.1, a sale to a private person to the
    /// day of its issue in block 10.3.
    ///
    /// The invoice is the EN 16931 one, as [`FacturX::prepare`](crate::FacturX::prepare) gives
    /// it, or as a received invoice reads. Its goods and services are told apart by its billing
    /// framework (BT-23); a mixed B2C sale needs [`mixed_sale`](Self::mixed_sale).
    ///
    /// # Errors
    ///
    /// `FX-REPORT-SCOPE` for a sale between two businesses established in France, which goes
    /// through e-invoicing, or an invoice that is not the declarant's; `FX-REPORT-MIXED` for a
    /// mixed B2C sale; `FX-REPORT-PERIOD` for an invoice issued outside the period;
    /// `FX-REPORT-RATE` for a rate the report does not take.
    pub fn invoice(&mut self, invoice: &en16931::Invoice) -> Result<&mut Self, Error> {
        self.add(invoice, None)
    }

    /// Adds a B2C sale of goods and services together, `nature` saying which each line is.
    ///
    /// # Errors
    ///
    /// As [`invoice`](Self::invoice).
    pub fn mixed_sale(
        &mut self,
        invoice: &en16931::Invoice,
        nature: impl Fn(&en16931::invoice::InvoiceLine) -> crate::Nature,
    ) -> Result<&mut Self, Error> {
        self.add(invoice, Some(&nature))
    }

    /// Adds B2C sales by their totals: those of `date`, in `currency`, of `category`, at
    /// `rate`. Amounts add up; a credit note's are negative.
    ///
    /// # Errors
    ///
    /// `FX-REPORT-PERIOD` for a day outside the period; `FX-REPORT-RATE` for a rate the report
    /// does not take.
    pub fn day_total(
        &mut self,
        date: Date,
        currency: &str,
        category: Category,
        rate: Decimal,
        taxable: Decimal,
        vat: Decimal,
    ) -> Result<&mut Self, Error> {
        self.header.within(date, "la vente")?;
        let rate = known_rate(rate)?;
        let key = (date, currency.trim().to_ascii_uppercase(), category);
        let day = self.days.entry(key).or_default();
        let total = day.rates.entry(rate).or_default();
        total.taxable += taxable;
        total.vat += vat;
        Ok(self)
    }

    /// Says how many sales the [`day_total`](Self::day_total)s of `date`, in `currency`, of
    /// `category` gather, such as the tickets of a till's Z report (`TransactionsCount`). Counts
    /// add up, and each invoice added the same day counts one more.
    ///
    /// # Errors
    ///
    /// `FX-REPORT-PERIOD` for a day outside the period.
    pub fn day_count(
        &mut self,
        date: Date,
        currency: &str,
        category: Category,
        sales: u64,
    ) -> Result<&mut Self, Error> {
        self.header.within(date, "la vente")?;
        let key = (date, currency.trim().to_ascii_uppercase(), category);
        self.days.entry(key).or_default().count += sales;
        Ok(self)
    }

    fn add(
        &mut self,
        invoice: &en16931::Invoice,
        nature: Option<&dyn Fn(&en16931::invoice::InvoiceLine) -> crate::Nature>,
    ) -> Result<&mut Self, Error> {
        let number = invoice.number.clone().unwrap_or_default();
        let date = invoice.issue_date.ok_or_else(|| {
            report_error(
                "FX-REPORT-SCOPE",
                &format!("la facture {number} n'a pas de date."),
            )
        })?;
        self.header.within(date, &format!("la facture {number}"))?;
        let declarant = &self.header.declarant;
        let (own, other) = match declarant.role {
            Role::Seller => (&invoice.seller, &invoice.buyer),
            Role::Buyer => (&invoice.buyer, &invoice.seller),
        };
        if registered_siren(own).as_deref() != Some(declarant.siren.as_str()) {
            return Err(report_error(
                "FX-REPORT-SCOPE",
                &format!(
                    "la facture {number} n'est pas une {} du déclarant {} : son SIREN n'y figure pas.",
                    if declarant.role == Role::Seller {
                        "vente"
                    } else {
                        "achat"
                    },
                    declarant.siren
                ),
            ));
        }
        let business = is_business(other);
        if business && established(own) && established(other) {
            return Err(report_error(
                "FX-REPORT-SCOPE",
                &format!(
                    "la facture {number} est entre deux entreprises établies en France : elle passe par la facturation électronique, pas par l'e-reporting."
                ),
            ));
        }
        if business {
            self.invoices.push(international(invoice, &number, date)?);
            return Ok(self);
        }
        if declarant.role == Role::Buyer {
            return Err(report_error(
                "FX-REPORT-SCOPE",
                &format!("la facture {number} n'a pas d'entreprise pour vendeur."),
            ));
        }
        self.b2c(invoice, date, &number, nature)?;
        Ok(self)
    }

    fn b2c(
        &mut self,
        invoice: &en16931::Invoice,
        date: Date,
        number: &str,
        nature: Option<&dyn Fn(&en16931::invoice::InvoiceLine) -> crate::Nature>,
    ) -> Result<(), Error> {
        let framework = invoice.business_process.as_deref().unwrap_or("S1");
        let default = match framework.chars().next() {
            Some('B') => Some(Category::Goods),
            Some('S') => Some(Category::Services),
            _ => None,
        };
        let sign = if is_credit(invoice) {
            -Decimal::ONE
        } else {
            Decimal::ONE
        };
        let currency = invoice
            .currency
            .as_ref()
            .map_or("EUR", |c| c.as_str())
            .to_owned();
        let to_euros = euro_ratio(invoice);
        // The taxable base of each (category, rate), from the lines and the document's
        // allowances and charges; the VAT of each rate from the breakdown, shared out pro rata.
        let mut bases: BTreeMap<(Category, Decimal, &str), Decimal> = BTreeMap::new();
        for line in &invoice.lines {
            let category = match (default, nature) {
                (Some(category), _) => category,
                (None, Some(nature)) => match nature(line) {
                    crate::Nature::Goods => Category::Goods,
                    _ => Category::Services,
                },
                (None, None) => {
                    return Err(report_error(
                        "FX-REPORT-MIXED",
                        &format!(
                            "la vente {number} mêle biens et services : ajoutez-la avec mixed_sale(&facture, |ligne| …), qui dit ce qu'est chaque ligne."
                        ),
                    ));
                }
            };
            let rate = rate_of(line.vat.rate);
            *bases
                .entry((category, rate, line.vat.category.as_str()))
                .or_default() += line.net_amount.into_decimal();
        }
        for (amount, vat, sign_of) in invoice
            .allowances
            .iter()
            .map(|a| (a.amount, &a.vat, -Decimal::ONE))
            .chain(
                invoice
                    .charges
                    .iter()
                    .map(|c| (c.amount, &c.vat, Decimal::ONE)),
            )
        {
            let category = default.unwrap_or(Category::Services);
            *bases
                .entry((category, rate_of(vat.rate), vat.category.as_str()))
                .or_default() += sign_of * amount.into_decimal();
        }
        let mut touched = std::collections::BTreeSet::new();
        for ((category, rate, vat_category), base) in bases {
            let category = if matches!(vat_category, "S" | "Z") {
                category
            } else {
                Category::NotSubjectToFrenchVat
            };
            let vat = share_of_vat(invoice, vat_category, rate, base);
            let vat =
                (vat * to_euros).round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
            let rate = if category == Category::NotSubjectToFrenchVat {
                Decimal::ZERO
            } else {
                rate
            };
            self.day_total(date, &currency, category, rate, sign * base, sign * vat)?;
            touched.insert((date, currency.trim().to_ascii_uppercase(), category));
        }
        for key in touched {
            if let Some(day) = self.days.get_mut(&key) {
                day.count += 1;
            }
        }
        Ok(())
    }

    /// The report's XML.
    ///
    /// # Errors
    ///
    /// `FX-REPORT-EMPTY` when nothing was added; `FX-REPORT-SIREN`, `FX-REPORT-PLATFORM`,
    /// `FX-REPORT-ID`, `FX-REPORT-PERIOD` or `FX-REPORT-PARTY` when the header cannot be right.
    pub fn xml(&self) -> Result<String, Error> {
        if self.invoices.is_empty() && self.days.is_empty() {
            return Err(report_error(
                "FX-REPORT-EMPTY",
                "le rapport ne contient rien : aucun rapport n'est dû sans opération.",
            ));
        }
        let created = self.header.created()?;
        let id = self.header.id("TRX", &created);
        self.header.check(&id, &created)?;
        let mut xml = String::new();
        self.header.write(&mut xml, &id, &created);
        xml.push_str("  <TransactionsReport>\n");
        self.header.period(&mut xml);
        for invoice in &self.invoices {
            xml.push_str(invoice);
        }
        for ((date, currency, category), day) in &self.days {
            let taxable: Decimal = day.rates.values().map(|r| r.taxable).sum();
            let vat: Decimal = day.rates.values().map(|r| r.vat).sum();
            let _ = write!(
                xml,
                "    <Transactions>\n      <Date>{}</Date>\n      <TransactionsCurrency>{}</TransactionsCurrency>\n      <CategoryCode>{}</CategoryCode>\n      <TaxExclusiveAmount>{}</TaxExclusiveAmount>\n      <TaxTotal>{}</TaxTotal>\n",
                compact(*date),
                escape(currency),
                category.code(),
                money(taxable),
                money(vat)
            );
            if day.count > 0 {
                let _ = writeln!(
                    xml,
                    "      <TransactionsCount>{}</TransactionsCount>",
                    day.count
                );
            }
            for (rate, total) in &day.rates {
                let _ = write!(
                    xml,
                    "      <TaxSubtotal>\n        <TaxPercent>{}</TaxPercent>\n        <TaxableAmount>{}</TaxableAmount>\n        <TaxTotal>{}</TaxTotal>\n      </TaxSubtotal>\n",
                    percent(*rate),
                    money(total.taxable),
                    money(total.vat)
                );
            }
            xml.push_str("    </Transactions>\n");
        }
        xml.push_str("  </TransactionsReport>\n</Report>\n");
        Ok(xml)
    }
}

/// The payments report: payments of international invoices (10.2) and B2C payments per day
/// (10.4), in euros, VAT included, per rate.
///
/// Payments are reported where VAT is due on receipt: services (unless the seller opted for VAT
/// on debits, or the buyer self-assesses the VAT), and deposits.
#[derive(Debug, Clone)]
pub struct PaymentsReport {
    header: Header,
    invoices: Vec<(String, Date, Date, BTreeMap<Decimal, Decimal>)>,
    days: BTreeMap<Date, BTreeMap<Decimal, Decimal>>,
}

impl PaymentsReport {
    /// An initial report of the payments `declarant` collected from `start` to `end`, both
    /// included.
    #[must_use]
    pub fn new(declarant: Declarant, sender: Sender, start: Date, end: Date) -> Self {
        Self {
            header: Header {
                id: None,
                corrective: false,
                created_at: None,
                start,
                end,
                declarant,
                sender,
            },
            invoices: Vec::new(),
            days: BTreeMap::new(),
        }
    }

    /// As [`TransactionsReport::corrective`].
    #[must_use]
    pub fn corrective(mut self) -> Self {
        self.header.corrective = true;
        self
    }

    /// As [`TransactionsReport::id`], `PAY-<SIREN>-<start>-<end>` by default.
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.header.id = Some(id.into());
        self
    }

    /// As [`TransactionsReport::created_at`].
    #[must_use]
    pub fn created_at(mut self, date: Date, seconds: u32) -> Self {
        self.header.created_at = Some((date, seconds.min(86_399)));
        self
    }

    /// A payment of an international invoice, numbered `number` and issued on `issued`,
    /// collected on `paid_on`: the amount collected at each rate, in euros, VAT included.
    ///
    /// # Errors
    ///
    /// `FX-REPORT-PERIOD` for a payment outside the period, `FX-REPORT-RATE` for a rate the
    /// report does not take, `FX-REPORT-AMOUNT` for an amount that is not positive.
    pub fn invoice_payment(
        &mut self,
        number: &str,
        issued: Date,
        paid_on: Date,
        amounts: &[(Decimal, Decimal)],
    ) -> Result<&mut Self, Error> {
        self.header
            .within(paid_on, &format!("le paiement de la facture {number}"))?;
        let amounts = per_rate(amounts)?;
        self.invoices
            .push((number.to_owned(), issued, paid_on, amounts));
        Ok(self)
    }

    /// The payment in full of an international invoice in euros, on `paid_on`.
    ///
    /// # Errors
    ///
    /// As [`invoice_payment`](Self::invoice_payment); `FX-REPORT-AMOUNT` for an invoice in
    /// another currency, whose payment in euros only the bank statement knows.
    pub fn invoice_paid(
        &mut self,
        invoice: &en16931::Invoice,
        paid_on: Date,
    ) -> Result<&mut Self, Error> {
        let amounts = paid_per_rate(invoice)?;
        let number = invoice.number.clone().unwrap_or_default();
        let issued = invoice.issue_date.unwrap_or(paid_on);
        self.invoice_payment(&number, issued, paid_on, &amounts)
    }

    /// B2C payments collected on `date`: the amount at each rate, in euros, VAT included. They
    /// add up with the other payments of the day.
    ///
    /// # Errors
    ///
    /// As [`invoice_payment`](Self::invoice_payment).
    pub fn day_payments(
        &mut self,
        date: Date,
        amounts: &[(Decimal, Decimal)],
    ) -> Result<&mut Self, Error> {
        self.header.within(date, "le paiement")?;
        let amounts = per_rate(amounts)?;
        let day = self.days.entry(date).or_default();
        for (rate, amount) in amounts {
            *day.entry(rate).or_default() += amount;
        }
        Ok(self)
    }

    /// The payment in full of a B2C sale in euros, on `paid_on`, added to that day's.
    ///
    /// # Errors
    ///
    /// As [`invoice_paid`](Self::invoice_paid).
    pub fn sale_paid(
        &mut self,
        invoice: &en16931::Invoice,
        paid_on: Date,
    ) -> Result<&mut Self, Error> {
        let amounts = paid_per_rate(invoice)?;
        self.day_payments(paid_on, &amounts)
    }

    /// The report's XML.
    ///
    /// # Errors
    ///
    /// As [`TransactionsReport::xml`].
    pub fn xml(&self) -> Result<String, Error> {
        if self.invoices.is_empty() && self.days.is_empty() {
            return Err(report_error(
                "FX-REPORT-EMPTY",
                "le rapport ne contient rien : aucun rapport n'est dû sans paiement.",
            ));
        }
        let created = self.header.created()?;
        let id = self.header.id("PAY", &created);
        self.header.check(&id, &created)?;
        let mut xml = String::new();
        self.header.write(&mut xml, &id, &created);
        xml.push_str("  <PaymentsReport>\n");
        self.header.period(&mut xml);
        let subtotals = |xml: &mut String, amounts: &BTreeMap<Decimal, Decimal>, indent: &str| {
            for (rate, amount) in amounts {
                let _ = write!(
                    xml,
                    "{indent}<SubTotals>\n{indent}  <TaxPercent>{}</TaxPercent>\n{indent}  <CurrencyCode>EUR</CurrencyCode>\n{indent}  <Amount>{}</Amount>\n{indent}</SubTotals>\n",
                    percent(*rate),
                    money(*amount)
                );
            }
        };
        for (number, issued, paid_on, amounts) in &self.invoices {
            let _ = write!(
                xml,
                "    <Invoice>\n      <InvoiceID>{}</InvoiceID>\n      <IssueDate>{}</IssueDate>\n      <Payment>\n        <Date>{}</Date>\n",
                escape(number),
                compact(*issued),
                compact(*paid_on)
            );
            subtotals(&mut xml, amounts, "        ");
            xml.push_str("      </Payment>\n    </Invoice>\n");
        }
        for (date, amounts) in &self.days {
            let _ = write!(
                xml,
                "    <Transactions>\n      <Payment>\n        <Date>{}</Date>\n",
                compact(*date)
            );
            subtotals(&mut xml, amounts, "        ");
            xml.push_str("      </Payment>\n    </Transactions>\n");
        }
        xml.push_str("  </PaymentsReport>\n</Report>\n");
        Ok(xml)
    }
}

/// Block 10.1 for one invoice.
fn international(invoice: &en16931::Invoice, number: &str, issued: Date) -> Result<String, Error> {
    let type_code = invoice.type_code.as_ref().map_or("380", |c| c.as_str());
    if !TYPE_CODES.contains(&type_code) {
        return Err(report_error(
            "FX-REPORT-SCOPE",
            &format!(
                "la facture {number} est de type {type_code}, que l'e-reporting ne reçoit pas."
            ),
        ));
    }
    let currency = invoice.currency.as_ref().map_or("EUR", |c| c.as_str());
    let mut xml = String::new();
    let _ = write!(
        xml,
        "    <Invoice>\n      <ID>{}</ID>\n      <IssueDate>{}</IssueDate>\n      <TypeCode>{type_code}</TypeCode>\n      <CurrencyCode>{}</CurrencyCode>\n",
        escape(number),
        compact(issued),
        escape(currency)
    );
    if let Some(due) = invoice.due_date {
        let _ = writeln!(xml, "      <DueDate>{}</DueDate>", compact(due));
    }
    if let Some(code) = &invoice.vat_point_date_code {
        let _ = writeln!(
            xml,
            "      <TaxDueDateTypeCode>{}</TaxDueDateTypeCode>",
            escape(code.as_str())
        );
    }
    let _ = write!(
        xml,
        "      <BusinessProcess>\n        <ID>{}</ID>\n        <TypeID>urn.cpro.gouv.fr:1p0:ereporting</TypeID>\n      </BusinessProcess>\n",
        escape(invoice.business_process.as_deref().unwrap_or("B1"))
    );
    for preceding in &invoice.preceding_invoices {
        let _ = write!(
            xml,
            "      <ReferencedDocument>\n        <ID>{}</ID>\n",
            escape(preceding.reference.as_str())
        );
        if let Some(date) = preceding.issue_date {
            let _ = writeln!(xml, "        <IssueDate>{}</IssueDate>", compact(date));
        }
        xml.push_str("      </ReferencedDocument>\n");
    }
    party(&mut xml, "Seller", &invoice.seller);
    party(&mut xml, "Buyer", &invoice.buyer);
    if let Some(period) = &invoice.invoicing_period {
        xml.push_str("      <InvoicePeriod>\n");
        if let Some(start) = period.start {
            let _ = writeln!(xml, "        <StartDate>{}</StartDate>", compact(start));
        }
        if let Some(end) = period.end {
            let _ = writeln!(xml, "        <EndDate>{}</EndDate>", compact(end));
        }
        xml.push_str("      </InvoicePeriod>\n");
    }
    let vat_in_euros = if currency.eq_ignore_ascii_case("EUR") {
        invoice.totals.vat_total
    } else {
        invoice.totals.vat_total_accounting
    };
    let _ = write!(
        xml,
        "      <MonetaryTotal>\n        <TaxExclusiveAmount>{}</TaxExclusiveAmount>\n        <TaxAmount CurrencyCode=\"EUR\">{}</TaxAmount>\n      </MonetaryTotal>\n",
        money(invoice.totals.taxable_total.into_decimal()),
        money(vat_in_euros.map_or(Decimal::ZERO, InvoiceAmount::into_decimal))
    );
    for row in &invoice.vat_breakdown {
        breakdown(&mut xml, row)?;
    }
    xml.push_str("    </Invoice>\n");
    Ok(xml)
}

fn breakdown(xml: &mut String, row: &VatBreakdown) -> Result<(), Error> {
    let rate = known_rate(rate_of(row.rate))?;
    let _ = write!(
        xml,
        "      <TaxSubTotal>\n        <TaxableAmount>{}</TaxableAmount>\n        <TaxAmount>{}</TaxAmount>\n        <TaxCategory>\n          <Code>{}</Code>\n          <Percent>{}</Percent>\n",
        money(row.taxable_amount.into_decimal()),
        money(row.tax_amount.into_decimal()),
        escape(row.category.as_str()),
        percent(rate)
    );
    if let Some(reason) = &row.exemption_reason {
        let _ = writeln!(
            xml,
            "          <TaxExemptionReason>{}</TaxExemptionReason>",
            escape(reason)
        );
    }
    if let Some(code) = &row.exemption_reason_code {
        let _ = writeln!(
            xml,
            "          <TaxExemptionReasonCode>{}</TaxExemptionReasonCode>",
            escape(code.as_str())
        );
    }
    xml.push_str("        </TaxCategory>\n      </TaxSubTotal>\n");
    Ok(())
}

/// A seller or buyer of block 10.1: its SIREN in France; abroad, its VAT number in the
/// European Union, otherwise its country and name (annex 7, G2.19).
fn party(xml: &mut String, tag: &str, party: &Party) {
    let country = country(party);
    let vat = party.vat_identifier.as_deref().filter(|v| !is_blank(v));
    let (scheme, id) = match registered_siren(party) {
        Some(siren) if established(party) => ("0002", siren),
        _ if EU_COUNTRIES.contains(&country.as_str()) && vat.is_some() => {
            ("0223", normalize(vat.unwrap_or_default()))
        }
        _ => {
            let name: String = party
                .name
                .as_deref()
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_whitespace())
                .take(16)
                .collect();
            ("0227", format!("{country}{name}"))
        }
    };
    let _ = write!(
        xml,
        "      <{tag}>\n        <CompanyId schemeId=\"{scheme}\">{}</CompanyId>\n",
        escape(&id)
    );
    if let Some(vat) = vat {
        let _ = writeln!(
            xml,
            "        <TaxRegistrationId qualifyingId=\"VAT\">{}</TaxRegistrationId>",
            escape(&normalize(vat))
        );
    }
    let _ = write!(
        xml,
        "        <PostalAddress>\n          <CountryId>{country}</CountryId>\n        </PostalAddress>\n      </{tag}>\n"
    );
}

fn country(party: &Party) -> String {
    party
        .address
        .country
        .as_ref()
        .map_or("FR", |c| c.as_str())
        .to_ascii_uppercase()
}

/// Established where e-invoicing applies, rather than abroad (or in French Guiana and Mayotte,
/// where VAT does not apply and sales are e-reported).
fn established(party: &Party) -> bool {
    E_INVOICING_COUNTRIES.contains(&country(party).as_str())
}

/// A business rather than a private person: it has a legal registration or a VAT number.
fn is_business(party: &Party) -> bool {
    party.legal_registration.is_some()
        || party
            .vat_identifier
            .as_deref()
            .is_some_and(|v| !is_blank(v))
}

fn is_credit(invoice: &en16931::Invoice) -> bool {
    invoice
        .type_code
        .as_ref()
        .is_some_and(|c| matches!(c.as_str(), "381" | "261" | "396" | "502" | "503"))
}

/// What one unit of the invoice's currency is worth in euros, from its VAT in both.
fn euro_ratio(invoice: &en16931::Invoice) -> Decimal {
    let euros = invoice
        .currency
        .as_ref()
        .is_none_or(|c| c.as_str() == "EUR");
    match (
        euros,
        invoice.totals.vat_total,
        invoice.totals.vat_total_accounting,
    ) {
        (false, Some(vat), Some(in_euros)) if !vat.is_zero() => {
            in_euros.into_decimal() / vat.into_decimal()
        }
        _ => Decimal::ONE,
    }
}

/// The VAT of `base` at `rate`: its share of its breakdown row's VAT.
fn share_of_vat(
    invoice: &en16931::Invoice,
    category: &str,
    rate: Decimal,
    base: Decimal,
) -> Decimal {
    invoice
        .vat_breakdown
        .iter()
        .find(|row| row.category.as_str() == category && rate_of(row.rate) == rate)
        .map_or(Decimal::ZERO, |row| {
            let taxable = row.taxable_amount.into_decimal();
            if taxable.is_zero() {
                Decimal::ZERO
            } else {
                row.tax_amount.into_decimal() * base / taxable
            }
        })
}

/// What an invoice in euros comes to at each rate, VAT included.
fn paid_per_rate(invoice: &en16931::Invoice) -> Result<Vec<(Decimal, Decimal)>, Error> {
    let number = invoice.number.as_deref().unwrap_or_default();
    if invoice
        .currency
        .as_ref()
        .is_some_and(|c| c.as_str() != "EUR")
    {
        return Err(report_error(
            "FX-REPORT-AMOUNT",
            &format!(
                "la facture {number} n'est pas en euros : déclarez son paiement avec les montants reçus en euros (invoice_payment ou day_payments)."
            ),
        ));
    }
    Ok(invoice
        .vat_breakdown
        .iter()
        .map(|row| {
            (
                rate_of(row.rate),
                row.taxable_amount.into_decimal() + row.tax_amount.into_decimal(),
            )
        })
        .collect())
}

fn per_rate(amounts: &[(Decimal, Decimal)]) -> Result<BTreeMap<Decimal, Decimal>, Error> {
    let mut per_rate = BTreeMap::new();
    for &(rate, amount) in amounts {
        if amount <= Decimal::ZERO {
            return Err(report_error(
                "FX-REPORT-AMOUNT",
                &format!(
                    "un paiement déclaré est positif (ici {amount}) : un remboursement se corrige par un rapport rectificatif."
                ),
            ));
        }
        *per_rate.entry(known_rate(rate)?).or_default() += amount;
    }
    if per_rate.is_empty() {
        return Err(report_error(
            "FX-REPORT-AMOUNT",
            "un paiement sans montant ne se déclare pas.",
        ));
    }
    Ok(per_rate)
}

fn rate_of(rate: Option<Percentage>) -> Decimal {
    rate.map_or(Decimal::ZERO, Percentage::into_decimal)
        .normalize()
}

/// One of the VAT rates of France the administration's flows accept (annex 7, G1.24).
pub(crate) fn is_known_rate(rate: Decimal) -> bool {
    RATES.contains(&rate.normalize())
}

fn known_rate(rate: Decimal) -> Result<Decimal, Error> {
    let rate = rate.normalize();
    if RATES.contains(&rate) {
        Ok(rate)
    } else {
        Err(report_error(
            "FX-REPORT-RATE",
            &format!(
                "le taux de {rate} % n'existe pas en France : l'e-reporting prend 0, 0,9, 1,05, 1,75, 2,1, 5,5, 7, 8,5, 9,2, 9,6, 10, 13, 19,6, 20 ou 20,6 %."
            ),
        ))
    }
}

fn report_error(code: &str, why: &str) -> Error {
    Error::Report(format!("[{code}] E-reporting : {why}"))
}

/// `AAAAMMJJ`.
fn compact(date: Date) -> String {
    format!("{:04}{:02}{:02}", date.year(), date.month(), date.day())
}

fn iso(date: Date) -> String {
    format!("{:02}/{:02}/{:04}", date.day(), date.month(), date.year())
}

fn money(amount: Decimal) -> String {
    format!(
        "{:.2}",
        amount.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
    )
}

fn percent(rate: Decimal) -> String {
    rate.normalize().to_string()
}

pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Today in UTC, and the seconds since midnight.
pub(crate) fn now() -> Result<(Date, u32), Error> {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| report_error("FX-REPORT-PERIOD", &format!("l'horloge est fausse ({e}).")))?
        .as_secs();
    let day = i64::try_from(seconds / 86_400).unwrap_or_default();
    let date = Date::from_epoch_day(day)
        .map_err(|e| report_error("FX-REPORT-PERIOD", &format!("l'horloge est fausse ({e}).")))?;
    Ok((date, u32::try_from(seconds % 86_400).unwrap_or_default()))
}
