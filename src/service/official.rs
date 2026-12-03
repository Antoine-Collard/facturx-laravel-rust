//! The rules of the French flow as their publisher writes them: the schematron FR CTC of the
//! FNFE-MPE (XP Z12-012), run by `einvoice-validator` without Java.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use einvoice_validator::{FetchOptions, Report, RuleSetCache, Severity, Syntax, Validator, pdf};

use super::inspect::{Inspection, Official, OfficialFinding, OfficialReport, inspect};
use crate::error::Error;
use crate::french;

/// The rule sets of the FNFE-MPE package this crate picks from, in the order of [`RuleSet`].
const NAMES: [&str; 9] = [
    "fr-ctc-factur-x-en16931",
    "fr-ctc-factur-x-extended",
    "fr-ctc-factur-x-basic-wl",
    "fr-ctc-cii-en16931",
    "fr-ctc-cii-extended-ctc-fr",
    "fr-ctc-ubl-en16931",
    "fr-ctc-ubl-extended-ctc-fr",
    "fr-ctc-flux10",
    "fr-ctc-cdar",
];

/// The family `einvoice-validator` downloads them with.
const FAMILY: &str = "fr-ctc";

/// The official rules of the French flow, loaded once and used for every received invoice.
///
/// The FNFE-MPE does not allow the rules to be redistributed, so they are not in this crate:
/// [`fetch`](Self::fetch) (or `laravel facturx:rules`) downloads its published package once,
/// checked against the SHA-256 that `einvoice-validator` pins, into a cache;
/// [`load`](Self::load) reads them from there and never downloads anything.
///
/// ```no_run
/// use facturx_laravel_rust::OfficialRules;
///
/// let rules = OfficialRules::load()?;
/// # let bytes = Vec::new();
/// let inspection = rules.inspect(&bytes); // EN 16931, the FR-* rules, then the official ones
/// println!("{inspection}");
/// # Ok::<(), facturx_laravel_rust::Error>(())
/// ```
///
/// Preparing a rule set takes about a quarter of a second, on its first use; checking an invoice
/// then takes a few milliseconds. Load the rules once and keep them: the service provider
/// registers them in the container.
pub struct OfficialRules {
    cache: RuleSetCache,
    /// Each rule set of [`NAMES`], prepared on first use.
    loaded: [OnceLock<Validator>; NAMES.len()],
}

impl fmt::Debug for OfficialRules {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OfficialRules")
            .field("cache", &self.cache.root())
            .finish_non_exhaustive()
    }
}

impl OfficialRules {
    /// The rules from the cache: `EINVOICE_VALIDATOR_CACHE`, or the platform's cache directory.
    ///
    /// # Errors
    ///
    /// `FX-RULES-MISSING` when they were never fetched, `FX-RULES` when the cache cannot be read
    /// or a file in it is not the one published.
    pub fn load() -> Result<Self, Error> {
        Self::from_cache(RuleSetCache::new().map_err(failed)?)
    }

    /// The rules from the cache in `dir`, such as `storage/framework/facturx-rules`.
    ///
    /// # Errors
    ///
    /// As [`load`](Self::load).
    pub fn load_from(dir: impl Into<PathBuf>) -> Result<Self, Error> {
        Self::from_cache(RuleSetCache::at(dir))
    }

    /// Downloads the rules into the cache of [`load`](Self::load) when they are not there yet,
    /// then loads them.
    ///
    /// # Errors
    ///
    /// `FX-RULES` when the download fails or a file is not the one published.
    pub fn fetch() -> Result<Self, Error> {
        let cache = RuleSetCache::new().map_err(failed)?;
        cache.fetch(FAMILY, &FetchOptions::new()).map_err(failed)?;
        Self::from_cache(cache)
    }

    /// As [`fetch`](Self::fetch), into the cache in `dir`.
    ///
    /// # Errors
    ///
    /// As [`fetch`](Self::fetch).
    pub fn fetch_into(dir: impl Into<PathBuf>) -> Result<Self, Error> {
        let cache = RuleSetCache::at(dir);
        cache.fetch(FAMILY, &FetchOptions::new()).map_err(failed)?;
        Self::from_cache(cache)
    }

    /// Checks that the rules are there by preparing the most used rule set.
    fn from_cache(cache: RuleSetCache) -> Result<Self, Error> {
        let rules = Self {
            cache,
            loaded: Default::default(),
        };
        rules.validator(RuleSet::FacturXEn16931)?;
        Ok(rules)
    }

    /// Where the rules are cached.
    #[must_use]
    pub fn cache_dir(&self) -> &Path {
        self.cache.root()
    }

    /// The version of the rules, such as `1.4.0.04`.
    #[must_use]
    pub fn version(&self) -> &str {
        self.loaded[RuleSet::FacturXEn16931 as usize]
            .get()
            .map_or("", |validator| validator.rule_set().version())
    }

    fn validator(&self, rule_set: RuleSet) -> Result<&Validator, Error> {
        let slot = &self.loaded[rule_set as usize];
        if let Some(validator) = slot.get() {
            return Ok(validator);
        }
        let validator = self.cache.load(rule_set.name()).map_err(failed)?;
        Ok(slot.get_or_init(|| validator))
    }

    /// Reads a received invoice as [`FacturX::inspect`](crate::FacturX::inspect) does, then runs
    /// the official rules on it when its seller is established in France.
    ///
    /// The rule set follows the document: for a Factur-X PDF, the one of its profile (EN 16931,
    /// EXTENDED, BASIC WL); for CII or UBL XML, or another profile, the EN 16931 rules of its
    /// syntax, or its EXTENDED-CTC-FR rules when it declares an extended profile.
    #[must_use]
    pub fn inspect(&self, bytes: &[u8]) -> Inspection {
        let mut inspection = inspect(bytes);
        let in_france = inspection
            .invoice()
            .is_none_or(|invoice| french::is_french(&invoice.seller));
        inspection.official = Some(if in_france {
            self.run(bytes)
        } else {
            Official::NotApplicable
        });
        inspection
    }

    /// Runs the official rules on an e-reporting file
    /// ([`ereporting`](crate::ereporting), rule set `fr-ctc-flux10`) or a life-cycle status
    /// ([`status`](crate::status), rule set `fr-ctc-cdar`), as a platform will before taking it.
    ///
    /// The rules of flux 10 are its schematron only: the order of its elements, which the
    /// `DGFiP`'s XSD sets, is not checked there.
    #[must_use]
    pub fn check(&self, xml: &[u8]) -> Official {
        let head = String::from_utf8_lossy(&xml[..xml.len().min(4096)]);
        let rule_set = if head.contains("<Report>") || head.contains("<Report ") {
            RuleSet::Flux10
        } else if head.contains("CrossDomainAcknowledgementAndResponse") {
            RuleSet::Cdar
        } else {
            return Official::Failed(
                "le document n'est ni un fichier d'e-reporting ni un statut CDAR.".to_owned(),
            );
        };
        self.validate(rule_set, xml.to_vec())
    }

    fn validate(&self, rule_set: RuleSet, xml: Vec<u8>) -> Official {
        let validator = match self.validator(rule_set) {
            Ok(validator) => validator,
            Err(e) => return Official::Failed(format!("{e}")),
        };
        match validator.validate_owned(xml) {
            // A stylesheet stopped by an error leaves its rules unchecked: nothing says it conforms.
            Ok(report) if !report.is_complete() => Official::Failed(format!(
                "une partie des règles de {} n'a pas pu s'exécuter sur ce document.",
                report.rule_set.name
            )),
            Ok(report) => Official::Ran(summarize(&report)),
            Err(e) => Official::Failed(format!("{e}.")),
        }
    }

    fn run(&self, bytes: &[u8]) -> Official {
        let in_pdf = pdf::is_pdf(bytes);
        let xml = if in_pdf {
            match pdf::extract(bytes) {
                Ok(embedded) => embedded.xml.data,
                Err(e) => return Official::Failed(format!("le PDF ne livre pas de XML : {e}.")),
            }
        } else {
            bytes.to_vec()
        };
        let Some(syntax) = Syntax::detect(&xml) else {
            return Official::Failed("le document n'est ni du CII ni de l'UBL.".to_owned());
        };
        let rule_set = RuleSet::pick(in_pdf, syntax, &specification(&xml));
        self.validate(rule_set, xml)
    }
}

/// A rule set of [`NAMES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RuleSet {
    FacturXEn16931,
    FacturXExtended,
    FacturXBasicWl,
    CiiEn16931,
    CiiExtended,
    UblEn16931,
    UblExtended,
    Flux10,
    Cdar,
}

impl RuleSet {
    fn name(self) -> &'static str {
        NAMES[self as usize]
    }

    /// The rule set for a document of `syntax` whose specification identifier (BT-24) is
    /// `specification`, embedded in a PDF or not.
    fn pick(in_pdf: bool, syntax: Syntax, specification: &str) -> Self {
        let specification = specification.to_ascii_lowercase();
        let extended = specification.contains("extended");
        if syntax == Syntax::Ubl {
            return if extended {
                Self::UblExtended
            } else {
                Self::UblEn16931
            };
        }
        match (in_pdf, extended) {
            (true, true) => Self::FacturXExtended,
            (true, false) if specification.contains("basicwl") => Self::FacturXBasicWl,
            (true, false) if specification == "urn:cen.eu:en16931:2017" => Self::FacturXEn16931,
            (_, true) => Self::CiiExtended,
            _ => Self::CiiEn16931,
        }
    }
}

/// The specification identifier (BT-24) of a CII or UBL document, or `""`.
fn specification(xml: &[u8]) -> String {
    let text = String::from_utf8_lossy(xml);
    // The text of the first element whose name ends `tag`, past the first `from`.
    let text_of = |from: &str, tag: &str| -> Option<String> {
        let rest = &text[text.find(from)?..];
        let rest = &rest[rest.find(tag)? + tag.len()..];
        Some(rest[..rest.find('<')?].trim().to_owned())
    };
    // CII: the ID of GuidelineSpecifiedDocumentContextParameter; UBL: CustomizationID.
    text_of("GuidelineSpecifiedDocumentContextParameter", "ID>")
        .or_else(|| text_of("<", "CustomizationID>"))
        .unwrap_or_default()
}

fn summarize(report: &Report) -> OfficialReport {
    OfficialReport {
        rule_set: report.rule_set.name.clone(),
        version: report.rule_set.version.clone(),
        schema_errors: report
            .schema_errors
            .iter()
            .map(ToString::to_string)
            .collect(),
        findings: report
            .findings()
            .map(|finding| OfficialFinding {
                rule: finding.id.clone(),
                fatal: finding.severity == Severity::Fatal,
                location: finding.location.clone(),
                message: finding.text.clone(),
            })
            .collect(),
    }
}

fn failed(e: einvoice_validator::Error) -> Error {
    match e {
        einvoice_validator::Error::NotCached { dir, .. } => Error::Rules(format!(
            "[FX-RULES-MISSING] Les règles officielles du flux français (schématron FR CTC de la FNFE-MPE) ne sont pas dans le cache {}. Lancez `laravel facturx:rules` pour les télécharger, ou OfficialRules::fetch().",
            dir.display()
        )),
        e => Error::Rules(format!(
            "[FX-RULES] Les règles officielles du flux français ne peuvent pas être chargées : {e}. Relancez `laravel facturx:rules` ; si l'erreur revient, videz le cache avec `einvoice-validate rules clear`."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_set_follows_the_container_syntax_and_profile() {
        let en16931 = "urn:cen.eu:en16931:2017";
        let extended = "urn:cen.eu:en16931:2017#conformant#urn:factur-x.eu:1p0:extended";
        let basic = "urn:cen.eu:en16931:2017#compliant#urn:factur-x.eu:1p0:basic";
        let basic_wl = "urn:factur-x.eu:1p0:basicwl";
        let cases = [
            (true, Syntax::Cii, en16931, RuleSet::FacturXEn16931),
            (true, Syntax::Cii, extended, RuleSet::FacturXExtended),
            (true, Syntax::Cii, basic_wl, RuleSet::FacturXBasicWl),
            (true, Syntax::Cii, basic, RuleSet::CiiEn16931),
            (false, Syntax::Cii, en16931, RuleSet::CiiEn16931),
            (false, Syntax::Cii, extended, RuleSet::CiiExtended),
            (false, Syntax::Ubl, en16931, RuleSet::UblEn16931),
            (false, Syntax::Ubl, "urn:x:EXTENDED", RuleSet::UblExtended),
        ];
        for (in_pdf, syntax, specification, expected) in cases {
            assert_eq!(
                RuleSet::pick(in_pdf, syntax, specification),
                expected,
                "{specification}"
            );
        }
    }

    #[test]
    fn the_specification_is_read_from_cii_and_ubl() {
        let cii = "<rsm:CrossIndustryInvoice><rsm:ExchangedDocumentContext><ram:GuidelineSpecifiedDocumentContextParameter>
            <ram:ID> urn:cen.eu:en16931:2017 </ram:ID></ram:GuidelineSpecifiedDocumentContextParameter>";
        assert_eq!(specification(cii.as_bytes()), "urn:cen.eu:en16931:2017");
        let ubl = "<Invoice><cbc:CustomizationID>urn:cen.eu:en16931:2017</cbc:CustomizationID>";
        assert_eq!(specification(ubl.as_bytes()), "urn:cen.eu:en16931:2017");
        assert_eq!(specification(b"<Invoice/>"), "");
    }

    #[test]
    fn every_rule_set_has_its_name() {
        for (index, rule_set) in [
            RuleSet::FacturXEn16931,
            RuleSet::FacturXExtended,
            RuleSet::FacturXBasicWl,
            RuleSet::CiiEn16931,
            RuleSet::CiiExtended,
            RuleSet::UblEn16931,
            RuleSet::UblExtended,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(rule_set as usize, index);
            assert!(rule_set.name().starts_with("fr-ctc-"));
        }
    }
}
