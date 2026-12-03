use std::fmt;
use std::path::PathBuf;
use std::sync::Mutex;

use en16931::Validated;
use en16931::profiles::En16931;

use crate::config::FacturXConfig;
use crate::error::Error;
use crate::model::{Invoice, Seller, Settings};
use crate::{french, mapping, mentions, view};

mod fake;
mod inspect;
#[cfg(feature = "official-rules")]
mod official;
#[cfg(feature = "pdf")]
mod pdf;
mod prepared;

pub use inspect::{Inspection, Official, OfficialFinding, OfficialReport};
#[cfg(feature = "official-rules")]
pub use official::OfficialRules;
#[cfg(feature = "pdf")]
pub use pdf::InvoicePdf;
pub use prepared::Prepared;

/// Issues Factur-X invoices for the configured seller, and inspects received ones.
///
/// Registered by [`crate::FacturXServiceProvider`]; inject it in a handler:
///
#[cfg_attr(feature = "pdf", doc = "```")]
#[cfg_attr(not(feature = "pdf"), doc = "```ignore")]
/// # use laravel::container::Inject;
/// # use facturx_laravel_rust::{Address, Customer, Date, FacturX, Invoice, InvoicePdf, Line, Nature};
/// # use rust_decimal::dec;
/// pub async fn show(facturx: Inject<FacturX>) -> laravel::Result<InvoicePdf> {
/// #   let customer = Customer::business(
/// #       "Globex SAS",
/// #       "222222226",
/// #       Address::new("5 avenue des Tilleuls", "75011", "Paris"),
/// #   );
/// #   let invoice = Invoice::new("F-2026-00042", Date::new(2026, 12, 2)?, customer)
/// #       .nature(Nature::Services)
/// #       .line(Line::new("Accompagnement", dec!(1), dec!(1500), dec!(20)));
///     facturx.pdf(&invoice).await
/// }
/// ```
pub struct FacturX {
    seller: Result<Seller, Vec<&'static str>>,
    settings: Settings,
    /// The application's `resources/pdf`, where a published template overrides the bundled one.
    resources: Option<PathBuf>,
    /// The renderer of the published template, built on first use.
    #[cfg(feature = "pdf")]
    published: std::sync::OnceLock<typst_laravel::Typst>,
    /// On a fake, what was issued.
    issued: Option<Mutex<Vec<Invoice>>>,
    /// On a fake, the last number of each series, counted in memory instead of the database.
    #[cfg(feature = "database")]
    numbers: Mutex<std::collections::HashMap<String, i64>>,
}

impl fmt::Debug for FacturX {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FacturX")
            .field("seller", &self.seller.as_ref().map(|s| &s.name))
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

impl FacturX {
    /// A service issuing invoices for `seller`.
    #[must_use]
    pub fn new(seller: Seller, settings: Settings) -> Self {
        Self::build(Ok(seller), settings)
    }

    /// A service built from the configuration. An incomplete seller is reported when an invoice
    /// is issued, so that an application that only receives invoices needs no seller.
    #[must_use]
    pub fn from_config(config: &FacturXConfig) -> Self {
        Self::build(config.seller_or_missing(), config.settings())
    }

    fn build(seller: Result<Seller, Vec<&'static str>>, settings: Settings) -> Self {
        Self {
            seller,
            settings,
            resources: None,
            #[cfg(feature = "pdf")]
            published: std::sync::OnceLock::new(),
            issued: None,
            #[cfg(feature = "database")]
            numbers: Mutex::default(),
        }
    }

    /// Looks for a published template in `resources` (the application's `resources/pdf`).
    #[must_use]
    pub fn with_resources(mut self, resources: impl Into<PathBuf>) -> Self {
        self.resources = Some(resources.into());
        self
    }

    /// The seller.
    ///
    /// # Errors
    ///
    /// [`Error::SellerNotConfigured`] naming the missing environment variables.
    pub fn seller(&self) -> Result<&Seller, Error> {
        self.seller
            .as_ref()
            .map_err(|missing| Error::SellerNotConfigured(missing.clone()))
    }

    /// The payment terms, VAT regime and template.
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Maps the invoice to EN 16931, then runs the French checks and the EN 16931 validation.
    ///
    /// # Errors
    ///
    /// [`Error::SellerNotConfigured`], [`Error::Input`], [`Error::French`] or [`Error::En16931`].
    pub fn prepare(&self, invoice: &Invoice) -> Result<Prepared, Error> {
        let mut seller = self.seller()?.clone();
        seller.tidy();
        let mut invoice = invoice.clone();
        invoice.tidy();

        let mentions = mentions::mentions(&self.settings, &invoice, &seller.name);
        let model = mapping::build(&seller, &self.settings, &invoice, &mentions)?;
        let origin = french::Origin::Issued {
            business_customer: invoice.customer.business,
        };
        let issues = french::check(&model, origin);
        if !issues.is_empty() {
            return Err(Error::French(issues));
        }
        let proof = Validated::<En16931>::new(model)
            .map_err(|rejected| Error::En16931(rejected.report().to_string()))?;
        let view = view::build(&seller, &invoice, proof.invoice(), &mentions);
        Ok(Prepared::new(proof, view))
    }

    /// The invoice as UN/CEFACT CII XML.
    ///
    /// # Errors
    ///
    /// As [`prepare`](Self::prepare).
    pub fn xml(&self, invoice: &Invoice) -> Result<String, Error> {
        Ok(self.issue(invoice)?.xml())
    }

    /// Embeds the invoice into a PDF/A-3 you rendered yourself.
    ///
    /// # Errors
    ///
    /// As [`prepare`](Self::prepare), or [`Error::Embed`].
    pub fn embed(&self, pdf_a3: &[u8], invoice: &Invoice) -> Result<Vec<u8>, Error> {
        self.issue(invoice)?.embed(pdf_a3)
    }
}
