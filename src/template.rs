//! The invoice template: the bundled source, and its publication to the application.

use std::fs;
use std::path::{Path, PathBuf};

use crate::model::Settings;

#[cfg(feature = "pdf")]
mod bundled;
#[cfg(feature = "pdf")]
pub(crate) use bundled::{NAME as BUNDLED_TEMPLATE, renderer as bundled_typst};

/// The bundled template's source, also what `facturx:template` publishes.
pub(crate) const TEMPLATE: &str = include_str!("../templates/invoice.typ");

/// The file of a template named with dots, as Typst resolves it: `facturx.invoice` is
/// `facturx/invoice.typ`. Empty segments are dropped, so that a stray dot cannot make the path
/// absolute (`.invoice` is `invoice.typ`, not `/invoice.typ`).
pub(crate) fn template_path(template: &str) -> PathBuf {
    let segments: Vec<&str> = template.split('.').filter(|s| !s.is_empty()).collect();
    PathBuf::from(format!("{}.typ", segments.join("/")))
}

/// Writes the bundled template where the configured one is looked up, under `resources`.
///
/// # Errors
///
/// When the file exists already, or cannot be written.
pub(crate) fn publish(resources: &Path, settings: &Settings) -> laravel::Result<PathBuf> {
    let path = resources.join(template_path(&settings.template));
    if path.exists() {
        return Err(laravel::Error::msg(format!(
            "[FX-TEMPLATE-EXISTS] {} existe déjà : le gabarit publié n'est jamais écrasé. Modifiez-le, ou supprimez-le pour republier le gabarit fourni.",
            path.display()
        )));
    }
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)?;
    }
    fs::write(&path, TEMPLATE)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_name_stays_under_resources() {
        assert_eq!(
            template_path("facturx.invoice"),
            Path::new("facturx/invoice.typ")
        );
        assert_eq!(template_path(".invoice"), Path::new("invoice.typ"));
        assert_eq!(
            template_path("facturx..invoice."),
            Path::new("facturx/invoice.typ")
        );
    }
}
