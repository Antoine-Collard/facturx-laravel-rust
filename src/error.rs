use std::fmt::Write as _;

use laravel::errors::Status;

use crate::french::Issue;

/// Why an invoice could not be issued.
///
/// One convention: the steps that need no application ([`prepare`](crate::FacturX::prepare),
/// [`xml`](crate::FacturX::xml), [`embed`](crate::FacturX::embed)) return this error; the ones
/// that render, store or send (`pdf`, `archive`, `mail`) return [`laravel::Result`], into which
/// this error converts, so `?` works in a handler.
///
/// Every message starts with a stable code in brackets, `[FX-…]`, which [`code`](Self::code)
/// returns; each French finding inside carries its own `[FR-…]` code. A message says what is
/// wrong, where, and what to do next.
#[derive(Debug, thiserror::Error, Status)]
#[non_exhaustive]
pub enum Error {
    /// The seller is not configured; the missing environment variables are named.
    #[error(
        "[FX-SELLER] Le vendeur n'est pas configuré : il manque {}. Renseignez-les dans .env \
         (FACTURX_SELLER_NAME, FACTURX_SELLER_SIREN, FACTURX_SELLER_STREET, \
         FACTURX_SELLER_POST_CODE et FACTURX_SELLER_CITY sont obligatoires), ou construisez le \
         service avec FacturX::new(seller, settings).",
        .0.join(", ")
    )]
    SellerNotConfigured(Vec<&'static str>),

    /// The configured template is unknown, or the application's `resources/pdf` is not known.
    #[error("{0}")]
    Template(String),

    /// A value of the invoice cannot be represented, such as an unknown country code.
    #[error("{0}")]
    #[status(422)]
    Input(String),

    /// The invoice breaks French rules.
    #[error("[FX-FRENCH] La facture ne respecte pas les règles françaises :{}", bullet_list(.0))]
    #[status(422)]
    French(Vec<Issue>),

    /// The invoice breaks EN 16931; the validation report follows.
    #[error(
        "[FX-EN16931] La facture n'est pas conforme à EN 16931. Chaque ligne du rapport donne le \
         code de la règle (BR-…) et le champ en cause ; corrigez-les puis recommencez :\n{0}"
    )]
    #[status(422)]
    En16931(String),

    /// The PDF could not carry the invoice.
    #[error(
        "[FX-EMBED] Impossible d'insérer la facture dans le PDF : {0}. Le PDF doit être un \
         PDF/A-3, non chiffré, sans facture déjà jointe ; FacturX::pdf produit un PDF qui convient."
    )]
    Embed(#[from] en16931_formats::zugferd::EmbedError),

    /// The official rules of the French flow are not in the cache, or cannot be loaded or
    /// fetched (feature `official-rules`).
    #[error("{0}")]
    Rules(String),

    /// The *plateforme agréée* refused a request, or cannot be reached or configured.
    #[error("{0}")]
    #[status(502)]
    Platform(String),

    /// An e-reporting file or a life-cycle status cannot be built from what was given.
    #[error("{0}")]
    #[status(422)]
    Report(String),
}

impl Error {
    /// The stable code of this error, such as `FX-VAT-RANGE`, to match on or to search the docs.
    /// For [`Error::French`] it is `FX-FRENCH`; each [`Issue`] inside has its own `FR-…` code.
    #[must_use]
    pub fn code(&self) -> &str {
        match self {
            Self::SellerNotConfigured(_) => "FX-SELLER",
            Self::French(_) => "FX-FRENCH",
            Self::En16931(_) => "FX-EN16931",
            Self::Embed(_) => "FX-EMBED",
            Self::Template(message)
            | Self::Input(message)
            | Self::Rules(message)
            | Self::Platform(message)
            | Self::Report(message) => leading_code(message),
        }
    }
}

/// The `FX-…` of a message that starts with `[FX-…]`.
fn leading_code(message: &str) -> &str {
    message
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
        .map_or("FX-INPUT", |(code, _)| code)
}

/// One `\n  - [CODE] issue` and its `À faire :` line per issue.
pub(crate) fn bullet_list(issues: &[Issue]) -> String {
    issues.iter().fold(String::new(), |mut out, issue| {
        let _ = write!(out, "\n  - {issue}\n    À faire : {}", issue.hint);
        out
    })
}
