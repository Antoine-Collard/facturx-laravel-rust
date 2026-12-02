use std::fmt;

use en16931_formats::{Policy, Received, Recommendation};

use super::FacturX;
use crate::error::bullet_list;
use crate::french::{self, Issue, Origin};

/// What a received invoice is worth: the EN 16931 decision and the French findings.
#[derive(Debug)]
#[non_exhaustive]
pub struct Inspection {
    /// The EN 16931 reading: the invoice, its profile, the report and the recommendation.
    pub received: Received,
    /// Where it falls short of French rules.
    pub french: Vec<Issue>,
}

impl Inspection {
    /// Accepted under EN 16931 and free of French findings.
    #[must_use]
    pub fn is_acceptable(&self) -> bool {
        self.received.recommendation == Recommendation::Accept && self.french.is_empty()
    }

    /// The EN 16931 invoice that was read, whether or not it is acceptable.
    #[must_use]
    pub fn invoice(&self) -> Option<&en16931::Invoice> {
        self.received.invoice.as_ref()
    }

    /// The invoice when it is acceptable, the inspection otherwise.
    ///
    /// # Errors
    ///
    /// The inspection itself, boxed, to report what is wrong.
    pub fn into_result(mut self) -> Result<en16931::Invoice, Box<Self>> {
        if !self.is_acceptable() {
            return Err(Box::new(self));
        }
        self.received.invoice.take().ok_or_else(|| Box::new(self))
    }
}

impl fmt::Display for Inspection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}", self.received)?;
        if self.french.is_empty() {
            write!(f, "Règles françaises : aucune anomalie.")
        } else {
            write!(f, "Règles françaises :{}", bullet_list(&self.french))
        }
    }
}

pub(crate) fn inspect(bytes: &[u8]) -> Inspection {
    let received = en16931_formats::receive(bytes, &Policy::default());
    let french = received
        .invoice
        .as_ref()
        .map(|invoice| french::check(invoice, Origin::Received))
        .unwrap_or_default();
    Inspection { received, french }
}

impl FacturX {
    /// Reads a received invoice (Factur-X or `ZUGFeRD` PDF, CII or UBL XML) and checks it.
    #[must_use]
    pub fn inspect(bytes: &[u8]) -> Inspection {
        inspect(bytes)
    }
}
