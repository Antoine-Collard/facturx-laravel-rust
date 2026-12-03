use en16931::Validated;
use en16931::profiles::En16931;
use en16931_formats::zugferd::{self, EmbedOptions};

use crate::error::Error;
use crate::view::View;

/// An invoice that passed every check: the EN 16931 proof and the view its PDF is rendered from.
#[derive(Debug)]
pub struct Prepared {
    pub(super) proof: Validated<En16931>,
    pub(super) view: View,
}

impl Prepared {
    pub(super) fn new(proof: Validated<En16931>, view: View) -> Self {
        Self { proof, view }
    }

    /// The EN 16931 invoice.
    #[must_use]
    pub fn invoice(&self) -> &en16931::Invoice {
        self.proof.invoice()
    }

    /// The proof that the invoice passed EN 16931.
    #[must_use]
    pub fn proof(&self) -> &Validated<En16931> {
        &self.proof
    }

    /// The data the PDF template renders.
    #[must_use]
    pub fn view(&self) -> &View {
        &self.view
    }

    /// The invoice as UN/CEFACT CII XML: the `factur-x.xml` a hybrid PDF carries, byte for byte.
    ///
    /// It follows the Factur-X schema, which names every deposit invoice of a final invoice in
    /// BG-3; strict CII D16B allows one.
    #[must_use]
    pub fn xml(&self) -> String {
        zugferd::payload(&self.proof).xml
    }

    /// Embeds the invoice into a PDF/A-3 you rendered yourself.
    ///
    /// # Errors
    ///
    /// [`Error::Embed`] when the PDF is not PDF/A-3, is encrypted, or already carries an invoice.
    pub fn embed(&self, pdf_a3: &[u8]) -> Result<Vec<u8>, Error> {
        Ok(zugferd::embed(
            pdf_a3,
            &self.proof,
            &EmbedOptions::default(),
        )?)
    }
}
