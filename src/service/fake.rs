use std::sync::{Mutex, PoisonError};

use super::{FacturX, Prepared};
use crate::error::Error;
use crate::model::{Address, Invoice, Seller, Settings};

impl FacturX {
    /// A fake for an application's tests. Invoices are checked exactly as for real, then recorded
    /// instead of rendered, so `pdf` returns an empty PDF.
    ///
    /// ```ignore
    /// let facturx = app.swap(FacturX::fake());
    /// app.post("/orders/7/invoice").await.assert_ok();
    /// facturx.assert_issued(|invoice| invoice.customer.name == "Globex SAS");
    /// ```
    ///
    /// The seller is a sample company; [`with_fake`](Self::with_fake) keeps your own. `archive`
    /// and `mail` still reach the storage and the mailer, so fake those too
    /// (`laravel::storage::fake("local")`, `laravel::mail::fake()`).
    #[must_use]
    pub fn fake() -> Self {
        let seller = Seller {
            name: "Entreprise de test SAS".to_owned(),
            siren: "111111118".to_owned(),
            vat_number: Some("FR44111111118".to_owned()),
            address: Address::new("1 rue de l'Essai", "75001", "Paris"),
            ..Seller::default()
        };
        Self::new(seller, Settings::default()).with_fake()
    }

    /// Makes this service a fake, keeping its seller and settings: see [`fake`](Self::fake).
    #[must_use]
    pub fn with_fake(mut self) -> Self {
        self.issued = Some(Mutex::default());
        self
    }

    /// The invoices a fake issued, in order.
    ///
    /// # Panics
    ///
    /// When the service is not a fake.
    #[must_use]
    pub fn issued(&self) -> Vec<Invoice> {
        let Some(issued) = &self.issued else {
            panic!("FacturX is not faked: use app.swap(FacturX::fake()) or .with_fake()");
        };
        issued
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Asserts that a fake issued an invoice that `matches`.
    ///
    /// # Panics
    ///
    /// When it did not, or when the service is not a fake.
    pub fn assert_issued(&self, matches: impl Fn(&Invoice) -> bool) {
        let issued = self.issued();
        let numbers: Vec<&str> = issued.iter().map(|i| i.number.as_str()).collect();
        assert!(
            issued.iter().any(matches),
            "no matching invoice was issued, only {numbers:?}"
        );
    }

    /// Asserts that a fake issued exactly `count` invoices.
    ///
    /// # Panics
    ///
    /// When it did not, or when the service is not a fake.
    pub fn assert_issued_count(&self, count: usize) {
        let issued = self.issued().len();
        assert_eq!(
            issued, count,
            "{issued} invoice(s) issued, {count} expected"
        );
    }

    /// Asserts that a fake issued nothing.
    ///
    /// # Panics
    ///
    /// When it did, or when the service is not a fake.
    pub fn assert_nothing_issued(&self) {
        self.assert_issued_count(0);
    }

    /// On a fake, the next number of `series`; `None` on a real service.
    #[cfg(feature = "database")]
    pub(crate) fn fake_next(&self, series: &str) -> Option<i64> {
        self.issued.as_ref()?;
        let mut numbers = self.numbers.lock().unwrap_or_else(PoisonError::into_inner);
        let last = numbers.entry(series.to_owned()).or_insert(0);
        *last += 1;
        Some(*last)
    }

    /// Prepares the invoice and, on a fake, records it.
    pub(super) fn issue(&self, invoice: &Invoice) -> Result<Prepared, Error> {
        let prepared = self.prepare(invoice)?;
        if let Some(issued) = &self.issued {
            issued
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(invoice.clone());
        }
        Ok(prepared)
    }
}
