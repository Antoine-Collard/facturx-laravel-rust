use std::fs;
use std::path::Path;

use laravel::Application;
use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::platform::{Document, FlowQuery, Platform};
use crate::service::{FacturX, Inspection};

/// Publish the invoice template to resources/pdf (as `FACTURX_TEMPLATE` names it), to change its layout.
#[command("facturx:template")]
pub async fn template(
    console: &mut Console,
    app: &Application,
    facturx: Inject<FacturX>,
) -> laravel::Result<()> {
    let resources = app.config().app.resource_path("pdf");
    let path = crate::template::publish(&resources, facturx.settings())?;
    console.success(format!("Gabarit publié : {}.", path.display()));
    Ok(())
}

/// Install the Factur-X skill for coding agents into `.agents/skills/` of the application.
#[command("facturx:skill")]
pub async fn skill(
    /// Replace the skill if it is already installed.
    #[arg(long)]
    force: bool,
    console: &mut Console,
    app: &Application,
) -> laravel::Result<()> {
    let path = crate::skill::install(&app.config().app.base_path, force)?;
    console.success(format!("Compétence installée : {}.", path.display()));
    console.line("Les agents la chargent d'après sa description ; ses références sont les pages de docs/ de ce paquet.");
    console.line("Après une mise à jour du paquet, relancez `laravel facturx:skill --force`.");
    Ok(())
}

/// Print where the docs of this version of the package are, and their index.
#[command("facturx:docs")]
pub async fn docs(
    /// Print only the directory.
    #[arg(long)]
    path: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs");
    if !directory.is_dir() {
        return Err(laravel::Error::msg(format!(
            "[FX-DOCS] Le dossier {} n'existe pas : les sources de facturx-laravel-rust ont été déplacées. Lancez `cargo fetch`, ou lisez les pages sur docs.rs/facturx-laravel-rust.",
            directory.display()
        )));
    }
    console.line(directory.display().to_string());
    if !path {
        console.line(include_str!("../docs/llms.txt"));
    }
    Ok(())
}

/// Check a received invoice: a Factur-X or `ZUGFeRD` PDF, or a CII or UBL XML file.
#[command("facturx:check")]
pub async fn check(
    /// The file to check.
    path: String,
    /// Also run the official rules of the French flow (feature `official-rules`, after
    /// `facturx:rules`).
    #[arg(long)]
    official: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let bytes = fs::read(&path).map_err(|e| {
        laravel::Error::msg(format!(
            "[FX-CHECK-READ] Impossible de lire « {path} » : {e}. Donnez le chemin d'un PDF Factur-X, ou d'un XML CII ou UBL."
        ))
    })?;
    let inspection = if official {
        inspect_officially(&bytes)?
    } else {
        FacturX::inspect(&bytes)
    };
    console.line(inspection.to_string());
    if inspection.is_acceptable() {
        console.success("Facture acceptable.");
        Ok(())
    } else {
        Err(laravel::Error::msg(format!(
            "[FX-CHECK] Facture refusée : {path} ne respecte pas EN 16931 ou les règles françaises ; chaque anomalie ci-dessus porte son code."
        )))
    }
}

/// Send a document to the plateforme agréée: a Factur-X PDF, a CII or UBL invoice, a CDAR status
/// or an e-reporting file.
#[command("facturx:send")]
pub async fn send(
    /// The file to send.
    path: String,
    console: &mut Console,
    platform: Inject<Platform>,
) -> laravel::Result<()> {
    let bytes = fs::read(&path).map_err(|e| {
        laravel::Error::msg(format!(
            "[FX-PLATFORM-READ] Impossible de lire « {path} » : {e}."
        ))
    })?;
    let name = Path::new(&path)
        .file_name()
        .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
    let document = Document::new(name, bytes)?;
    let sent = platform.send(&document).await?;
    console.success(format!(
        "Envoyé ({}) : flux {}, reçu le {}.",
        document.syntax().as_str(),
        sent.flow_id,
        sent.submitted_at
    ));
    console.line(format!(
        "Suivez son acquittement avec `laravel facturx:flow {}`.",
        sent.flow_id
    ));
    Ok(())
}

/// Show a flow the platform holds and its acknowledgement: pending, accepted, or refused and why.
#[command("facturx:flow")]
pub async fn flow(
    /// The flow id the platform gave.
    id: String,
    console: &mut Console,
    platform: Inject<Platform>,
) -> laravel::Result<()> {
    let flow = platform.flow(&id).await?;
    console.line(format!(
        "{} {} ({}, {}), mis à jour le {} : {}",
        flow.flow_id,
        flow.name,
        flow.flow_syntax,
        flow.flow_type,
        flow.updated_at,
        flow.acknowledgement.status
    ));
    for detail in &flow.acknowledgement.details {
        console.line(format!(
            "  {} {} {} {}",
            detail.level, detail.reason_code, detail.item, detail.reason_message
        ));
    }
    Ok(())
}

/// List the invoices received through the platform, or the statuses with --statuses.
#[command("facturx:received")]
pub async fn received(
    /// Only those updated after this date and time, RFC 3339 (2026-12-01T00:00:00Z).
    #[arg(long)]
    since: Option<String>,
    /// List the life-cycle statuses received instead.
    #[arg(long)]
    statuses: bool,
    console: &mut Console,
    platform: Inject<Platform>,
) -> laravel::Result<()> {
    let mut query = if statuses {
        FlowQuery::received_statuses()
    } else {
        FlowQuery::received_invoices()
    };
    if let Some(since) = since {
        query = query.updated_after(since);
    }
    let flows = platform.search(&query).await?;
    for flow in &flows {
        console.line(format!(
            "{}  {}  {}  {}",
            flow.flow_id, flow.updated_at, flow.flow_syntax, flow.name
        ));
    }
    console.success(format!("{} flux.", flows.len()));
    Ok(())
}

#[cfg(feature = "official-rules")]
fn inspect_officially(bytes: &[u8]) -> laravel::Result<Inspection> {
    Ok(crate::OfficialRules::load()?.inspect(bytes))
}

#[cfg(not(feature = "official-rules"))]
fn inspect_officially(_: &[u8]) -> laravel::Result<Inspection> {
    Err(laravel::Error::msg(
        "[FX-RULES-FEATURE] --official demande la fonctionnalité official-rules : ajoutez features = [\"official-rules\"] à facturx-laravel-rust dans Cargo.toml, puis lancez `laravel facturx:rules`.",
    ))
}

/// Download the official rules of the French flow (the FNFE-MPE schematron FR CTC) for
/// `facturx:check` and `OfficialRules`, once: their publisher does not allow them to be shipped.
#[cfg(feature = "official-rules")]
#[command("facturx:rules")]
pub async fn rules(console: &mut Console) -> laravel::Result<()> {
    let rules = crate::OfficialRules::fetch()?;
    console.success(format!(
        "Règles officielles du flux français {} prêtes : {}.",
        rules.version(),
        rules.cache_dir().display()
    ));
    Ok(())
}

#[cfg(all(test, not(feature = "official-rules")))]
mod tests {
    #[test]
    fn official_without_the_feature_says_how_to_enable_it() {
        let error = super::inspect_officially(b"").unwrap_err().to_string();
        assert!(error.starts_with("[FX-RULES-FEATURE]"), "{error}");
        assert!(error.contains("laravel facturx:rules"), "{error}");
    }
}
