use std::fmt::Write as _;
use std::path::PathBuf;

use super::{FacturX, Prepared};
use crate::error::Error;
use crate::identifiers::is_blank;
use crate::model::{DEFAULT_TEMPLATE, Invoice, Kind};
use crate::template::{BUNDLED_TEMPLATE, bundled_typst, template_path};
use crate::view::View;

/// A Factur-X PDF. Returned from a handler, it opens in the browser under its invoice number.
#[derive(Debug, Clone)]
pub struct InvoicePdf {
    filename: String,
    bytes: Vec<u8>,
    year: i32,
    kind: Kind,
    view: View,
}

impl InvoicePdf {
    fn new(prepared: Prepared, rendered: Vec<u8>, invoice: &Invoice) -> Result<Self, Error> {
        // A faked Typst renders no bytes; there is nothing to embed into.
        let bytes = if rendered.is_empty() {
            rendered
        } else {
            prepared.embed(&rendered)?
        };
        Ok(Self {
            filename: filename(&prepared.view.number),
            bytes,
            year: invoice.issue_date.year(),
            kind: invoice.kind,
            view: prepared.view,
        })
    }

    /// The PDF.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The PDF, by value.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// The file name, such as `F-2026-00042.pdf`.
    #[must_use]
    pub fn filename(&self) -> &str {
        &self.filename
    }

    /// The invoice number.
    #[must_use]
    pub fn number(&self) -> &str {
        &self.view.number
    }

    /// Where it is filed in the archive, under the year it was issued:
    /// `factures/2026/F-2026-00042.pdf`.
    #[must_use]
    pub fn archive_path(&self, directory: &str) -> String {
        join_path(directory, self.year, &self.filename)
    }
}

/// `directory/year/filename`, without a leading or doubled `/` when the directory is empty or
/// ends with one.
fn join_path(directory: &str, year: i32, filename: &str) -> String {
    [directory.trim_matches('/'), &year.to_string(), filename]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// The invoice number as a file name. Letters, digits, `-` and `_` are kept; every other byte is
/// written `%XX`, so that a number cannot name a path and two numbers never share a file
/// (`F/1` is `F%2F1.pdf`, `F+1` is `F%2B1.pdf`).
fn filename(number: &str) -> String {
    let mut stem = String::with_capacity(number.len());
    for byte in number.bytes() {
        if byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' {
            stem.push(char::from(byte));
        } else {
            let _ = write!(stem, "%{byte:02X}");
        }
    }
    format!("{stem}.pdf")
}

impl laravel::http::IntoResponse for InvoicePdf {
    fn into_response(self) -> laravel::http::Response {
        use laravel::http::header;

        (
            [
                (header::CONTENT_TYPE, "application/pdf".to_owned()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("inline; filename=\"{}\"", self.filename),
                ),
            ],
            self.bytes,
        )
            .into_response()
    }
}

impl FacturX {
    /// Renders the invoice to a Factur-X PDF: a PDF/A-3 that carries its own XML.
    ///
    /// The template is the configured one in the application's `resources/pdf`. The default,
    /// `facturx.invoice`, falls back to the bundled template until it is published with
    /// `facturx:template`; any other name must exist.
    ///
    /// # Errors
    ///
    /// As [`prepare`](Self::prepare), or when the template is missing or does not compile.
    pub async fn pdf(&self, invoice: &Invoice) -> laravel::Result<InvoicePdf> {
        let prepared = self.issue(invoice)?;
        let rendered = if self.issued.is_some() {
            typst_laravel::Pdf(Vec::new())
        } else if let Some(resources) = self.template_root()? {
            self.published
                .get_or_init(|| typst_laravel::Typst::new(resources))
                .archival(&self.settings.template, prepared.view())
                .await?
        } else {
            bundled_typst()?
                .archival(BUNDLED_TEMPLATE, prepared.view())
                .await?
        };
        Ok(InvoicePdf::new(prepared, rendered.0, invoice)?)
    }

    /// Renders with a [`Typst`](typst_laravel::Typst) you provide.
    ///
    /// The configured template must exist in that `Typst`'s root: the bundled template is not
    /// used as a fallback. A faked `Typst` renders nothing, and so does this: the PDF is empty.
    ///
    /// # Errors
    ///
    /// As [`prepare`](Self::prepare), or when the template is missing or does not compile.
    pub async fn pdf_with(
        &self,
        typst: &typst_laravel::Typst,
        invoice: &Invoice,
    ) -> laravel::Result<InvoicePdf> {
        let prepared = self.issue(invoice)?;
        let rendered = typst
            .archival(&self.settings.template, prepared.view())
            .await?;
        Ok(InvoicePdf::new(prepared, rendered.0, invoice)?)
    }

    /// Where the configured template lives: the application's `resources/pdf`, or `None` for the
    /// bundled template.
    fn template_root(&self) -> Result<Option<PathBuf>, Error> {
        let template = &self.settings.template;
        let default = template == DEFAULT_TEMPLATE;
        let Some(resources) = &self.resources else {
            return if default {
                Ok(None)
            } else {
                Err(Error::Template(format!(
                    "[FX-TEMPLATE-ROOT] Le gabarit « {template} » se cherche dans le dossier resources/pdf de l'application, que le service ne connaît pas. Appelez FacturX::with_resources(chemin), ou remettez FACTURX_TEMPLATE à « {DEFAULT_TEMPLATE} »."
                )))
            };
        };
        let path = resources.join(template_path(template));
        if path.exists() {
            Ok(Some(resources.clone()))
        } else if default {
            Ok(None)
        } else {
            Err(Error::Template(format!(
                "[FX-TEMPLATE-MISSING] Le gabarit {} est introuvable (FACTURX_TEMPLATE = « {template} »). Lancez « laravel facturx:template » pour le créer, ou corrigez FACTURX_TEMPLATE.",
                path.display()
            )))
        }
    }

    /// Files an issued PDF on the archive disk, under its year, and returns its path.
    ///
    /// An invoice must be kept as it was issued, so it refuses a path that is already taken. The
    /// check and the write are two calls to the disk: two processes archiving the same number at
    /// the same instant are not told apart, which gap-free numbering already rules out.
    ///
    /// # Errors
    ///
    /// When the disk is not configured or fails, or the invoice is already archived.
    pub async fn archive(&self, pdf: &InvoicePdf) -> laravel::Result<String> {
        let name = &self.settings.archive_disk;
        let unavailable = |e: laravel::Error| {
            laravel::Error::msg(format!(
                "[FX-ARCHIVE-DISK] Le disque « {name} » (FACTURX_DISK) n'est pas configuré ou ne répond pas : {e}. Vérifiez FACTURX_DISK et la configuration du stockage."
            ))
        };
        let disk = laravel::storage::disk(name).map_err(unavailable)?;
        let path = pdf.archive_path(&self.settings.archive_directory);
        if disk.exists(&path).await.map_err(unavailable)? {
            return Err(laravel::Error::msg(format!(
                "[FX-ARCHIVE-EXISTS] {path} est déjà archivée sur le disque « {name} » : une facture émise ne se remplace pas. Pour la corriger, émettez un avoir (Invoice::credit_note) puis une nouvelle facture sous un nouveau numéro."
            )));
        }
        disk.put(&path, pdf.bytes()).await.map_err(unavailable)?;
        Ok(path)
    }

    /// Sends the PDF by e-mail to `to`, with a short message in French. Replies go to the
    /// seller's e-mail address when it is configured.
    ///
    /// # Errors
    ///
    /// When the mail cannot be sent.
    pub async fn mail(&self, pdf: &InvoicePdf, to: &str) -> laravel::Result<()> {
        let view = &pdf.view;
        let amount = if pdf.kind == Kind::CreditNote {
            format!("d'un montant de {}", view.totals.due)
        } else if view.paid_in_full {
            format!(
                "d'un montant de {}, réglée le {}",
                view.totals.gross, view.due_date
            )
        } else {
            format!(
                "d'un montant de {}, à régler au plus tard le {}",
                view.totals.due, view.due_date
            )
        };
        let body = format!(
            "Bonjour,\n\nVeuillez trouver ci-joint {} n° {} du {}, {amount}.\n\nCordialement,\n{}",
            pdf.kind.attached_phrase(),
            view.number,
            view.date,
            view.seller.name
        );

        let mut message = laravel::mail::Message::new()
            .subject(format!(
                "{} {} — {}",
                view.title, view.number, view.seller.name
            ))
            .text(body)
            .attach(
                laravel::mail::Attachment::from_bytes(pdf.bytes.clone(), pdf.filename.clone())
                    .content_type("application/pdf"),
            );
        if let Some(email) = self
            .seller
            .as_ref()
            .ok()
            .and_then(|s| s.email.as_deref())
            .filter(|email| !is_blank(email))
        {
            message = message.reply_to(email);
        }
        laravel::mail::to(to.to_owned())
            .send(message)
            .await
            .map_err(|e| {
                laravel::Error::msg(format!(
                    "[FX-MAIL] L'envoi de la facture {} à {to} a échoué : {e}. Vérifiez l'adresse du destinataire et la configuration du mailer de l'application.",
                    view.number
                ))
            })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invoice_number_cannot_name_a_path_nor_share_a_file() {
        assert_eq!(filename("F-2026-00042"), "F-2026-00042.pdf");
        assert_eq!(filename("F/2026 0042"), "F%2F2026%200042.pdf");
        assert_eq!(filename("../../etc"), "%2E%2E%2F%2E%2E%2Fetc.pdf");
        assert_ne!(filename("F/1"), filename("F+1"));
        assert_ne!(filename("F/1"), filename("F%2F1"));
    }

    #[test]
    fn the_archive_path_has_one_slash_between_parts() {
        assert_eq!(
            join_path("factures", 2026, "F-1.pdf"),
            "factures/2026/F-1.pdf"
        );
        assert_eq!(
            join_path("factures/", 2026, "F-1.pdf"),
            "factures/2026/F-1.pdf"
        );
        assert_eq!(join_path("/a/b/", 2026, "F-1.pdf"), "a/b/2026/F-1.pdf");
        assert_eq!(join_path("", 2026, "F-1.pdf"), "2026/F-1.pdf");
        assert_eq!(join_path("/", 2026, "F-1.pdf"), "2026/F-1.pdf");
    }
}
