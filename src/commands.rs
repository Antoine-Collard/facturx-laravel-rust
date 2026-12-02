use std::fs;
use std::path::Path;

use laravel::Application;
use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::service::FacturX;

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
    console: &mut Console,
) -> laravel::Result<()> {
    let bytes = fs::read(&path).map_err(|e| {
        laravel::Error::msg(format!(
            "[FX-CHECK-READ] Impossible de lire « {path} » : {e}. Donnez le chemin d'un PDF Factur-X, ou d'un XML CII ou UBL."
        ))
    })?;
    let inspection = FacturX::inspect(&bytes);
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
