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
    /// What the official rules of the French flow found, when they were run: by
    /// `OfficialRules::inspect` (feature `official-rules`), not by [`FacturX::inspect`].
    pub official: Option<Official>,
}

/// The official rules of the French flow on a received invoice: the schematron FR CTC that the
/// FNFE-MPE publishes (XP Z12-012).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Official {
    /// They ran.
    Ran(OfficialReport),
    /// The seller is not established in France: the invoice is outside the French flow, whose
    /// rules do not apply to it.
    NotApplicable,
    /// They could not run on this document; why, in French.
    Failed(String),
}

/// What the official rules reported.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct OfficialReport {
    /// The rule set that ran, such as `fr-ctc-factur-x-en16931`.
    pub rule_set: String,
    /// Its version, such as `1.4.0.04`.
    pub version: String,
    /// Where the XML breaks the schema of the rule set; each one refuses the invoice.
    pub schema_errors: Vec<String>,
    /// The failed rules, in the order the schematron reports them.
    pub findings: Vec<OfficialFinding>,
}

/// One rule of the official schematron that the invoice breaks.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct OfficialFinding {
    /// The rule as the schematron names it, such as `BR-FR-05_BT-22_PMD` or `BR-CO-10`.
    pub rule: Option<String>,
    /// Whether it refuses the invoice; otherwise it is a warning.
    pub fatal: bool,
    /// The `XPath` of the element concerned.
    pub location: String,
    /// The schematron's message, as written.
    pub message: String,
}

impl Official {
    /// Whether nothing the official rules found refuses the invoice: no schema error, no fatal
    /// finding, or rules that do not apply. Rules that could not run refuse it: nothing then says
    /// it conforms.
    #[must_use]
    pub fn is_acceptable(&self) -> bool {
        match self {
            Self::Ran(report) => report.is_valid(),
            Self::NotApplicable => true,
            Self::Failed(_) => false,
        }
    }
}

impl OfficialReport {
    /// No schema error and no fatal finding.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.schema_errors.is_empty() && !self.findings.iter().any(|f| f.fatal)
    }
}

impl fmt::Display for OfficialFinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let level = if self.fatal {
            "bloquant"
        } else {
            "avertissement"
        };
        let rule = self.rule.as_deref().unwrap_or("sans code");
        write!(f, "[{rule}] {level} : {} ({})", self.message, self.location)
    }
}

impl fmt::Display for Official {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ran(report) => {
                write!(
                    f,
                    "Règles officielles du flux français ({} {}) : ",
                    report.rule_set, report.version
                )?;
                if report.schema_errors.is_empty() && report.findings.is_empty() {
                    return write!(f, "aucune anomalie.");
                }
                write!(
                    f,
                    "{}",
                    if report.is_valid() {
                        "conforme, avec des avertissements."
                    } else {
                        "non conforme."
                    }
                )?;
                for error in &report.schema_errors {
                    write!(f, "\n  - [schéma] bloquant : {error}")?;
                }
                for finding in &report.findings {
                    write!(f, "\n  - {finding}")?;
                }
                Ok(())
            }
            Self::NotApplicable => write!(
                f,
                "Règles officielles du flux français : non appliquées, le vendeur n'est pas établi en France."
            ),
            Self::Failed(why) => write!(
                f,
                "Règles officielles du flux français : vérification impossible, {why}"
            ),
        }
    }
}

impl Inspection {
    /// Accepted under EN 16931, free of French findings, and accepted by the official rules when
    /// they ran.
    #[must_use]
    pub fn is_acceptable(&self) -> bool {
        self.received.recommendation == Recommendation::Accept
            && self.french.is_empty()
            && self.official.as_ref().is_none_or(Official::is_acceptable)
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

impl Inspection {
    /// Why the invoice is not acceptable, one reason per check that refuses it; empty when it is.
    fn refusals(&self) -> Vec<String> {
        let mut refusals = Vec::new();
        match self.received.recommendation {
            Recommendation::Accept => {}
            Recommendation::Reject => refusals.push("EN 16931 la rejette".to_owned()),
            Recommendation::Undefined => refusals
                .push("ce n'est pas une facture EN 16931 (profil MINIMUM ou BASIC WL)".to_owned()),
        }
        match self.french.len() {
            0 => {}
            1 => refusals.push("1 anomalie aux règles françaises".to_owned()),
            n => refusals.push(format!("{n} anomalies aux règles françaises")),
        }
        if self
            .official
            .as_ref()
            .is_some_and(|official| !official.is_acceptable())
        {
            refusals.push("les règles officielles du flux français la refusent".to_owned());
        }
        refusals
    }
}

impl fmt::Display for Inspection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The verdict first: the EN 16931 report below may accept what the French rules refuse.
        let refusals = self.refusals();
        if refusals.is_empty() && self.official.is_none() {
            // `FacturX::inspect`: acceptable as far as it checked, which is not the official rules.
            writeln!(
                f,
                "Conclusion : facture acceptable selon EN 16931 et les règles françaises du paquet ; \
                 le schematron officiel du flux français n'a pas été exécuté (OfficialRules::inspect)."
            )?;
        } else if refusals.is_empty() {
            writeln!(f, "Conclusion : facture acceptable.")?;
        } else {
            writeln!(
                f,
                "Conclusion : facture à refuser : {}.",
                refusals.join(" ; ")
            )?;
        }
        writeln!(f, "{}", self.received)?;
        if self.french.is_empty() {
            write!(f, "Règles françaises : aucune anomalie.")?;
        } else {
            write!(f, "Règles françaises :{}", bullet_list(&self.french))?;
        }
        if let Some(official) = &self.official {
            write!(f, "\n{official}")?;
        }
        Ok(())
    }
}

pub(crate) fn inspect(bytes: &[u8]) -> Inspection {
    let received = en16931_formats::receive(bytes, &Policy::default());
    let french = received
        .invoice
        .as_ref()
        .map_or_default(|invoice| french::check(invoice, Origin::Received));
    Inspection {
        received,
        french,
        official: None,
    }
}

impl FacturX {
    /// Reads a received invoice (Factur-X or `ZUGFeRD` PDF, CII or UBL XML) and checks it.
    #[must_use]
    pub fn inspect(bytes: &[u8]) -> Inspection {
        inspect(bytes)
    }
}
