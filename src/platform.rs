//! The application's *plateforme agréée* (PA), through the standard API of AFNOR XP Z12-013
//! (June 2026): send invoices, life-cycle statuses and e-reporting, follow their acknowledgement,
//! collect what the platform received, and read the e-invoicing directory.
//!
//! Only a PA transmits to the administration; this client talks to the PA, never to the public
//! portal. It follows the norm's `OpenAPI` annexes A (Flow Service) and B (Directory Service),
//! version 1.3.0, which the FNFE-MPE publishes.

use std::fmt;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use laravel::http::client::{self, Attachment, PendingRequest};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::error::Error;

/// The format of a document sent to the platform (`flowSyntax`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Syntax {
    /// A Factur-X or `ZUGFeRD` PDF.
    FacturX,
    /// A UN/CEFACT CII XML invoice.
    Cii,
    /// A UBL XML invoice.
    Ubl,
    /// A life-cycle status (CDAR).
    Cdar,
    /// An e-reporting file (flux 10).
    Frr,
}

impl Syntax {
    /// The value of the norm: `Factur-X`, `CII`, `UBL`, `CDAR`, `FRR`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FacturX => "Factur-X",
            Self::Cii => "CII",
            Self::Ubl => "UBL",
            Self::Cdar => "CDAR",
            Self::Frr => "FRR",
        }
    }

    const fn mime(self) -> &'static str {
        match self {
            Self::FacturX => "application/pdf",
            _ => "application/xml",
        }
    }

    /// The syntax of a document, from its first bytes: a PDF, or the root element of the XML.
    #[must_use]
    pub fn detect(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"%PDF-") {
            return Some(Self::FacturX);
        }
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
        // The root element: the first start tag that is not a declaration, comment or processing
        // instruction.
        let root = head
            .match_indices('<')
            .map(|(at, _)| &head[at + 1..])
            .find(|rest| !rest.starts_with(['?', '!']))?;
        let name: String = root
            .chars()
            .take_while(|c| !c.is_whitespace() && !matches!(c, '>' | '/'))
            .collect();
        let local = name.rsplit(':').next().unwrap_or(&name);
        match local {
            "CrossIndustryInvoice" => Some(Self::Cii),
            "Invoice" | "CreditNote" => Some(Self::Ubl),
            "CrossDomainAcknowledgementAndResponse" => Some(Self::Cdar),
            "Report" => Some(Self::Frr),
            _ => None,
        }
    }
}

/// What the platform does with a flow (`processingRule`), the ten values of the norm: `B2B`
/// e-invoicing, `B2BInt` or `B2C` e-reporting… The platform computes it when it is not given;
/// a status or an e-reporting file is sent as `NotApplicable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProcessingRule {
    /// E-invoicing between businesses established in France.
    B2B,
    /// E-reporting of an international sale or purchase.
    B2BInt,
    /// E-reporting of a sale to a private person.
    B2C,
    /// E-invoicing to the public sector.
    B2G,
    /// To the public sector, international.
    B2GInt,
    /// Not a regulated flow.
    OutOfScope,
    /// To the public sector, not a regulated flow.
    B2GOutOfScope,
    /// Archived only, not transmitted.
    ArchiveOnly,
    /// A flow the rule does not apply to: a life-cycle status, an e-reporting file.
    NotApplicable,
    /// Not determined.
    Undefined,
}

impl ProcessingRule {
    const fn as_str(self) -> &'static str {
        match self {
            Self::B2B => "B2B",
            Self::B2BInt => "B2BInt",
            Self::B2C => "B2C",
            Self::B2G => "B2G",
            Self::B2GInt => "B2GInt",
            Self::OutOfScope => "OutOfScope",
            Self::B2GOutOfScope => "B2GOutOfScope",
            Self::ArchiveOnly => "ArchiveOnly",
            Self::NotApplicable => "NotApplicable",
            Self::Undefined => "Undefined",
        }
    }
}

/// A document to send: an invoice, a status or an e-reporting file.
#[derive(Debug, Clone)]
pub struct Document {
    name: String,
    syntax: Syntax,
    bytes: Vec<u8>,
    processing_rule: Option<ProcessingRule>,
    tracking_id: Option<String>,
}

impl Document {
    /// A document whose syntax is read from its content.
    ///
    /// # Errors
    ///
    /// `FX-PLATFORM-SYNTAX` when it is none of a PDF, CII, UBL, CDAR or e-reporting XML.
    pub fn new(name: impl Into<String>, bytes: impl Into<Vec<u8>>) -> Result<Self, Error> {
        let name = name.into();
        let bytes = bytes.into();
        let syntax = Syntax::detect(&bytes).ok_or_else(|| {
            Error::Platform(format!(
                "[FX-PLATFORM-SYNTAX] « {name} » n'est ni un PDF Factur-X, ni une facture CII ou UBL, ni un statut CDAR, ni un fichier d'e-reporting : la plateforme ne peut pas le recevoir."
            ))
        })?;
        Ok(Self::with_syntax(name, syntax, bytes))
    }

    /// A document of a known syntax. A status or an e-reporting file is sent as `NotApplicable`;
    /// an invoice leaves its processing rule to the platform.
    #[must_use]
    pub fn with_syntax(name: impl Into<String>, syntax: Syntax, bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            name: name.into(),
            syntax,
            bytes: bytes.into(),
            processing_rule: matches!(syntax, Syntax::Cdar | Syntax::Frr)
                .then_some(ProcessingRule::NotApplicable),
            tracking_id: None,
        }
    }

    /// A Factur-X invoice rendered by this crate, named after its number.
    #[cfg(feature = "pdf")]
    #[must_use]
    pub fn invoice(pdf: &crate::InvoicePdf) -> Self {
        Self::with_syntax(pdf.filename(), Syntax::FacturX, pdf.bytes().to_vec())
            .tracking_id(pdf.number())
    }

    /// Says what the platform does with it, instead of letting it decide.
    #[must_use]
    pub fn processing_rule(mut self, rule: ProcessingRule) -> Self {
        self.processing_rule = Some(rule);
        self
    }

    /// Your own reference for it, 64 characters at most, to find it again with
    /// [`FlowQuery::tracking_id`].
    #[must_use]
    pub fn tracking_id(mut self, id: impl Into<String>) -> Self {
        self.tracking_id = Some(id.into());
        self
    }

    /// The syntax sent to the platform.
    #[must_use]
    pub fn syntax(&self) -> Syntax {
        self.syntax
    }

    fn flow_info(&self) -> Value {
        let digest = Sha256::digest(&self.bytes);
        let sha256 = digest
            .iter()
            .fold(String::with_capacity(64), |mut hex, byte| {
                use std::fmt::Write as _;
                let _ = write!(hex, "{byte:02x}");
                hex
            });
        let mut info = json!({
            "name": self.name,
            "flowSyntax": self.syntax.as_str(),
            "sha256": sha256,
        });
        if let Some(rule) = self.processing_rule {
            info["processingRule"] = json!(rule.as_str());
        }
        if let Some(id) = &self.tracking_id {
            info["trackingId"] = json!(id);
        }
        info
    }
}

/// What the platform answered on receiving a document: its flow id. The acknowledgement comes
/// later, with [`Platform::flow`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Submitted {
    /// The platform's id of the flow.
    pub flow_id: String,
    /// When the platform received it.
    pub submitted_at: String,
}

/// A flow the platform holds: a document sent or received, with its acknowledgement.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Flow {
    /// The platform's id of the flow.
    pub flow_id: String,
    /// The sender's own reference, when given.
    #[serde(default)]
    pub tracking_id: Option<String>,
    /// The file name.
    #[serde(default)]
    pub name: String,
    /// `Factur-X`, `CII`, `UBL`, `CDAR` or `FRR`.
    #[serde(default)]
    pub flow_syntax: String,
    /// `CustomerInvoice` (sent), `SupplierInvoice` (received), `CustomerInvoiceLC`… as the
    /// platform classifies it.
    #[serde(default)]
    pub flow_type: String,
    /// `Out` for what the application sent, `In` for what it receives.
    #[serde(default)]
    pub flow_direction: String,
    /// `B2B`, `B2BInt`, `B2C`…
    #[serde(default)]
    pub processing_rule: String,
    #[allow(missing_docs, reason = "dates the platform gives")]
    #[serde(default)]
    pub submitted_at: String,
    /// Changes when the acknowledgement does.
    #[serde(default)]
    pub updated_at: String,
    /// The platform's technical checks.
    #[serde(default)]
    pub acknowledgement: Acknowledgement,
}

/// The platform's technical checks of a flow: anti-virus, integrity, format and unicity. A
/// business refusal of an invoice comes as a life-cycle status instead.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct Acknowledgement {
    /// `Pending`, `Ok` or `Error`.
    #[serde(default)]
    pub status: String,
    /// What went wrong, with a reason code such as `InvalidSchema` or `AlreadyExistingFlow`.
    #[serde(default)]
    pub details: Vec<AcknowledgementDetail>,
}

/// One finding of the platform's checks.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct AcknowledgementDetail {
    /// `Error` or `Warning`.
    #[serde(default)]
    pub level: String,
    /// What it refers to.
    #[serde(default)]
    pub item: String,
    /// `InvalidSchema`, `VirusFound`, `ChecksumMismatch`, `AlreadyExistingFlow`…
    #[serde(default)]
    pub reason_code: String,
    #[allow(missing_docs, reason = "the platform's message")]
    #[serde(default)]
    pub reason_message: String,
}

impl Flow {
    /// The platform accepted it.
    #[must_use]
    pub fn is_accepted(&self) -> bool {
        self.acknowledgement.status == "Ok"
    }

    /// The platform refused it; [`Acknowledgement::details`] says why.
    #[must_use]
    pub fn is_refused(&self) -> bool {
        self.acknowledgement.status == "Error"
    }
}

/// Which flows to list, from [`Platform::search`]. Criteria add up.
#[derive(Debug, Clone, Default)]
pub struct FlowQuery {
    filters: serde_json::Map<String, Value>,
}

impl FlowQuery {
    /// Invoices received from suppliers.
    #[must_use]
    pub fn received_invoices() -> Self {
        Self::default()
            .filter("flowDirection", json!(["In"]))
            .filter("flowType", json!(["SupplierInvoice"]))
    }

    /// Life-cycle statuses received: about the invoices sent (`CustomerInvoiceLC`) and those
    /// received (`SupplierInvoiceLC`).
    #[must_use]
    pub fn received_statuses() -> Self {
        Self::default()
            .filter("flowDirection", json!(["In"]))
            .filter(
                "flowType",
                json!(["CustomerInvoiceLC", "SupplierInvoiceLC"]),
            )
    }

    /// The flows sent with this reference.
    #[must_use]
    pub fn tracking_id(id: impl Into<String>) -> Self {
        Self::default().filter("trackingId", json!(id.into()))
    }

    /// Only flows updated strictly after this date and time, RFC 3339: the `updated_at` of the
    /// last flow handled, to collect only what is new.
    #[must_use]
    pub fn updated_after(self, date_time: impl Into<String>) -> Self {
        self.filter("updatedAfter", json!(date_time.into()))
    }

    /// Only flows whose acknowledgement is `Pending`, `Ok` or `Error`.
    #[must_use]
    pub fn acknowledged(self, status: impl Into<String>) -> Self {
        self.filter("ackStatus", json!(status.into()))
    }

    fn filter(mut self, name: &str, value: Value) -> Self {
        self.filters.insert(name.to_owned(), value);
        self
    }
}

/// Which file of a flow to download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DocType {
    /// As its sender sent it.
    Original,
    /// As the platform converted it, when it did.
    Converted,
    /// The readable PDF the platform made, when it did.
    ReadableView,
}

impl DocType {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::Converted => "Converted",
            Self::ReadableView => "ReadableView",
        }
    }
}

/// A line of the e-invoicing directory: where a company receives its invoices.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct DirectoryLine {
    /// The electronic invoicing address (BT-49 when invoicing this company).
    #[serde(default)]
    pub addressing_identifier: String,
    /// `WK` for a *plateforme agréée*, `DFH` for the public portal.
    #[serde(default)]
    pub platform_type: String,
    /// `Enabled`, `Disabled` or `Upcoming`.
    #[serde(default)]
    pub directory_line_status: String,
    /// The company's SIREN.
    #[serde(default)]
    pub siren: Option<String>,
    /// The facility, for a line at SIRET level.
    #[serde(default)]
    pub siret: Option<String>,
    /// The routing code, for a line at that level.
    #[serde(default)]
    pub routing_identifier: Option<String>,
    /// A suffix not attached to a facility.
    #[serde(default)]
    pub addressing_suffix: Option<String>,
}

/// A webhook subscription: the platform calls `callback_url` when a flow changes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Webhook {
    #[allow(missing_docs, reason = "the platform's id")]
    pub webhook_id: String,
    /// Given only on creation: keep it to check the calls' `Afnor-Signature`.
    #[serde(default)]
    pub signing_key: Option<String>,
    #[allow(missing_docs, reason = "where the platform calls")]
    #[serde(default)]
    pub callback_url: Option<String>,
}

/// How the application authenticates to its platform.
#[derive(Clone)]
#[non_exhaustive]
pub enum Credentials {
    /// A bearer token the platform issued.
    Token(String),
    /// An `OAuth2` client of the platform (client credentials flow, RFC 6749 § 4.4): the token is
    /// requested at `token_url`, then kept until it expires.
    Client {
        #[allow(missing_docs, reason = "OAuth2 client")]
        token_url: String,
        #[allow(missing_docs, reason = "OAuth2 client")]
        id: String,
        #[allow(missing_docs, reason = "OAuth2 client")]
        secret: String,
    },
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Token(_) => f.write_str("Token(..)"),
            Self::Client { token_url, id, .. } => f
                .debug_struct("Client")
                .field("token_url", token_url)
                .field("id", id)
                .finish_non_exhaustive(),
        }
    }
}

/// The application's *plateforme agréée*, through AFNOR XP Z12-013.
///
/// ```no_run
/// # use facturx_laravel_rust::platform::{Credentials, Document, FlowQuery, Platform};
/// # async fn send(pdf: Vec<u8>) -> Result<(), facturx_laravel_rust::Error> {
/// let platform = Platform::new(
///     "https://api.flow.example-pa.fr/flow-service",
///     Credentials::Token("…".to_owned()),
/// );
/// // Document::invoice(&pdf) for a PDF rendered by FacturX::pdf (feature `pdf`).
/// let sent = platform.send(&Document::new("F-2026-00042.pdf", pdf)?).await?;
/// let flow = platform.flow(&sent.flow_id).await?; // later: accepted, or refused and why
/// let received = platform.search(&FlowQuery::received_invoices()).await?;
/// # Ok(()) }
/// ```
#[derive(Debug)]
pub struct Platform {
    flow_url: String,
    directory_url: Option<String>,
    credentials: Credentials,
    organization_id: Option<String>,
    token: Mutex<Option<(String, Instant)>>,
}

/// The most pages a search follows, at 100 flows each.
const MAX_PAGES: usize = 100;

impl Platform {
    /// A platform whose Flow Service is at `flow_url`, such as
    /// `https://api.flow.example-pa.fr/flow-service` (without `/v1`).
    #[must_use]
    pub fn new(flow_url: impl Into<String>, credentials: Credentials) -> Self {
        Self {
            flow_url: flow_url.into().trim_end_matches('/').to_owned(),
            directory_url: None,
            credentials,
            organization_id: None,
            token: Mutex::new(None),
        }
    }

    /// The platform's Directory Service, such as
    /// `https://api.directory.example-pa.fr/directory-service`.
    #[must_use]
    pub fn with_directory(mut self, directory_url: impl Into<String>) -> Self {
        self.directory_url = Some(directory_url.into().trim_end_matches('/').to_owned());
        self
    }

    /// Acts for this organization, when a service provider holds the platform account for
    /// several companies (`Organization-Id`).
    #[must_use]
    pub fn for_organization(mut self, id: impl Into<String>) -> Self {
        self.organization_id = Some(id.into());
        self
    }

    /// Sends a document: the platform checks it, then transmits it.
    ///
    /// # Errors
    ///
    /// `FX-PLATFORM` when the platform refuses the request, `FX-PLATFORM-AUTH` when it refuses
    /// the credentials.
    pub async fn send(&self, document: &Document) -> Result<Submitted, Error> {
        let info = serde_json::to_vec(&document.flow_info()).map_err(|e| platform_error(&e))?;
        let request = self
            .request(client::post(format!("{}/v1/flows", self.flow_url)))
            .await?
            .attach(
                "flowInfo",
                Attachment::from_data(info, "flowInfo.json").mime("application/json"),
            )
            .attach(
                "file",
                Attachment::from_data(document.bytes.clone(), document.name.clone())
                    .mime(document.syntax.mime()),
            );
        decode(request.await, "l'envoi du document")
    }

    /// A flow, with its acknowledgement.
    ///
    /// # Errors
    ///
    /// As [`send`](Self::send).
    pub async fn flow(&self, flow_id: &str) -> Result<Flow, Error> {
        let request = self
            .request(client::get(format!("{}/v1/flows/{flow_id}", self.flow_url)))
            .await?
            .query([("docType", "Metadata")])
            .accept_json();
        decode(request.await, "la lecture du flux")
    }

    /// The flows that answer `query`, every page followed.
    ///
    /// # Errors
    ///
    /// As [`send`](Self::send).
    pub async fn search(&self, query: &FlowQuery) -> Result<Vec<Flow>, Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Page {
            #[serde(default)]
            next_cursor: Option<String>,
            #[serde(default)]
            results: Vec<Flow>,
        }
        let mut flows = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut body = json!({ "where": query.filters, "limit": 100 });
            if let Some(cursor) = &cursor {
                body["cursor"] = json!(cursor);
            }
            let request = self
                .request(client::post(format!("{}/v1/flows/search", self.flow_url)))
                .await?
                .json(body);
            let page: Page = decode(request.await, "la recherche des flux")?;
            flows.extend(page.results);
            match page.next_cursor {
                Some(next) if !next.is_empty() => cursor = Some(next),
                _ => return Ok(flows),
            }
        }
        // Pages remain: returning what was read would drop the rest without a word.
        Err(too_many("des flux", "FlowQuery::updated_after(..)"))
    }

    /// A file of a flow: what was received, or what was sent.
    ///
    /// # Errors
    ///
    /// As [`send`](Self::send).
    pub async fn download(&self, flow_id: &str, doc_type: DocType) -> Result<Vec<u8>, Error> {
        let request = self
            .request(client::get(format!("{}/v1/flows/{flow_id}", self.flow_url)))
            .await?
            .query([("docType", doc_type.as_str())])
            .accept("application/octet-stream");
        let response = checked(request.await, "le téléchargement du flux")?;
        Ok(response.bytes().to_vec())
    }

    /// The directory lines of a company, by SIREN, and SIRET when given: where it receives its
    /// invoices.
    ///
    /// # Errors
    ///
    /// `FX-PLATFORM-CONFIG` without a Directory Service; otherwise as [`send`](Self::send).
    #[allow(
        clippy::similar_names,
        reason = "the SIREN and the SIRET are the directory's two identifiers"
    )]
    pub async fn directory_lines(
        &self,
        siren: &str,
        siret: Option<&str>,
    ) -> Result<Vec<DirectoryLine>, Error> {
        #[derive(Deserialize)]
        struct Page {
            #[serde(default)]
            results: Vec<DirectoryLine>,
        }
        let Some(directory) = &self.directory_url else {
            return Err(Error::Platform(
                "[FX-PLATFORM-CONFIG] L'annuaire de la plateforme n'est pas configuré : renseignez FACTURX_PLATFORM_DIRECTORY_URL, ou Platform::with_directory(..).".to_owned(),
            ));
        };
        let mut filters = json!({ "siren": { "op": "strict", "value": siren } });
        if let Some(siret) = siret {
            filters["siret"] = json!({ "op": "strict", "value": siret });
        }
        let mut lines = Vec::new();
        let limit = 100;
        for page in 0..MAX_PAGES {
            let request = self
                .request(client::post(format!(
                    "{directory}/v1/directory-line/search"
                )))
                .await?
                .json(json!({ "filters": filters, "limit": limit, "ignore": page * limit }));
            let found: Page = decode(request.await, "la recherche dans l'annuaire")?;
            let full = found.results.len() == limit;
            lines.extend(found.results);
            if !full {
                return Ok(lines);
            }
        }
        Err(too_many("des lignes d'annuaire", "un SIRET"))
    }

    /// Asks the platform to call `callback_url` when a flow of these types changes, such as
    /// `SupplierInvoice` and `CustomerInvoiceLC`. Keep the returned signing key.
    ///
    /// # Errors
    ///
    /// As [`send`](Self::send).
    pub async fn subscribe(
        &self,
        callback_url: &str,
        flow_types: &[&str],
    ) -> Result<Webhook, Error> {
        let request = self
            .request(client::post(format!("{}/v1/webhooks", self.flow_url)))
            .await?
            .json(json!({ "callbackUrl": callback_url, "flowTypes": flow_types }));
        decode(request.await, "l'abonnement")
    }

    /// Cancels a webhook subscription.
    ///
    /// # Errors
    ///
    /// As [`send`](Self::send).
    pub async fn unsubscribe(&self, webhook_id: &str) -> Result<(), Error> {
        let request = self
            .request(client::delete(format!(
                "{}/v1/webhooks/{webhook_id}",
                self.flow_url
            )))
            .await?;
        checked(request.await, "le désabonnement").map(|_| ())
    }

    /// A request with the bearer token and the organization.
    async fn request(&self, request: PendingRequest) -> Result<PendingRequest, Error> {
        let mut request = request.token(self.bearer().await?);
        if let Some(organization) = &self.organization_id {
            request = request.header("Organization-Id", organization);
        }
        Ok(request)
    }

    /// The bearer token: the one given, or one obtained with the client credentials and kept
    /// until a minute before it expires.
    async fn bearer(&self) -> Result<String, Error> {
        #[derive(Deserialize)]
        struct Token {
            access_token: String,
            #[serde(default)]
            expires_in: Option<u64>,
        }
        let Credentials::Client {
            token_url,
            id,
            secret,
        } = &self.credentials
        else {
            let Credentials::Token(token) = &self.credentials else {
                unreachable!("two kinds of credentials");
            };
            return Ok(token.clone());
        };
        if let Some((token, until)) = self.token.lock().map_err(|e| platform_error(&e))?.as_ref()
            && Instant::now() < *until
        {
            return Ok(token.clone());
        }
        let response = client::post(token_url.as_str())
            .basic_auth(id, secret)
            .form([("grant_type", "client_credentials")])
            .accept_json()
            .await
            .map_err(|e| auth_error(&e.to_string()))?;
        if !response.successful() {
            return Err(auth_error(&format!("statut {}", response.status())));
        }
        let token: Token = response.json().map_err(|e| auth_error(&e.to_string()))?;
        let lifetime = Duration::from_secs(token.expires_in.unwrap_or(300).saturating_sub(60));
        *self.token.lock().map_err(|e| platform_error(&e))? =
            Some((token.access_token.clone(), Instant::now() + lifetime));
        Ok(token.access_token)
    }
}

/// A search that has more pages than [`MAX_PAGES`].
fn too_many(what: &str, narrow: &str) -> Error {
    Error::Platform(format!(
        "[FX-PLATFORM-SEARCH] La recherche {what} dépasse {} résultats : restreignez-la avec {narrow}.",
        MAX_PAGES * 100
    ))
}

fn platform_error(e: &dyn fmt::Display) -> Error {
    Error::Platform(format!("[FX-PLATFORM] {e}."))
}

fn auth_error(why: &str) -> Error {
    Error::Platform(format!(
        "[FX-PLATFORM-AUTH] La plateforme refuse les identifiants ({why}). Vérifiez FACTURX_PLATFORM_TOKEN, ou FACTURX_PLATFORM_TOKEN_URL, FACTURX_PLATFORM_CLIENT_ID et FACTURX_PLATFORM_CLIENT_SECRET."
    ))
}

/// The response when it is a success; otherwise the platform's error, with its `errorCode`.
fn checked(
    sent: Result<client::Response, client::Error>,
    what: &str,
) -> Result<client::Response, Error> {
    let response = sent.map_err(|e| {
        Error::Platform(format!(
            "[FX-PLATFORM] La plateforme ne répond pas pendant {what} : {e}. Vérifiez FACTURX_PLATFORM_FLOW_URL et la connexion."
        ))
    })?;
    if response.successful() {
        return Ok(response);
    }
    let status = response.status().as_u16();
    if matches!(status, 401 | 403) {
        return Err(auth_error(&format!("statut {status} pendant {what}")));
    }
    let body: Value = response.json().unwrap_or_default();
    let code = body["errorCode"].as_str().unwrap_or("sans code");
    let message = body["errorMessage"].as_str().unwrap_or_default();
    Err(Error::Platform(
        format!("[FX-PLATFORM] La plateforme refuse {what} : statut {status}, {code} {message}")
            .trim_end()
            .to_owned(),
    ))
}

fn decode<T: serde::de::DeserializeOwned>(
    sent: Result<client::Response, client::Error>,
    what: &str,
) -> Result<T, Error> {
    let response = checked(sent, what)?;
    response.json().map_err(|e| {
        Error::Platform(format!(
            "[FX-PLATFORM] La réponse de la plateforme pendant {what} ne suit pas XP Z12-013 : {e}."
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_syntax_is_read_from_the_document() {
        assert_eq!(Syntax::detect(b"%PDF-1.7 ..."), Some(Syntax::FacturX));
        assert_eq!(
            Syntax::detect(br#"<?xml version="1.0"?><rsm:CrossIndustryInvoice xmlns:rsm="x">"#),
            Some(Syntax::Cii)
        );
        assert_eq!(
            Syntax::detect(b"<!-- note --><Invoice xmlns=\"urn:oasis\">"),
            Some(Syntax::Ubl)
        );
        assert_eq!(
            Syntax::detect(b"<rsm:CrossDomainAcknowledgementAndResponse>"),
            Some(Syntax::Cdar)
        );
        assert_eq!(Syntax::detect(b"<Report xmlns=\"x\">"), Some(Syntax::Frr));
        assert_eq!(Syntax::detect(b"<html>"), None);
    }

    #[test]
    fn the_flow_info_carries_the_name_syntax_and_digest() {
        let document = Document::with_syntax("F-2026-00042.xml", Syntax::Cii, b"abc".to_vec())
            .processing_rule(ProcessingRule::B2B)
            .tracking_id("F-2026-00042");
        let info = document.flow_info();
        assert_eq!(info["name"], "F-2026-00042.xml");
        assert_eq!(info["flowSyntax"], "CII");
        assert_eq!(info["processingRule"], "B2B");
        assert_eq!(info["trackingId"], "F-2026-00042");
        // SHA-256 of "abc".
        assert_eq!(
            info["sha256"],
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
