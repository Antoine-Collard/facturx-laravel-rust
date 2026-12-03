//! The agent skill the package ships, and its installation into an application.

use std::fs;
use std::path::{Path, PathBuf};

/// The skill's folder name under `.agents/skills/`, and its `name` in the frontmatter.
pub(crate) const NAME: &str = "factur-x-invoicing";

/// Every file of the installed skill, relative to its folder. The references are the package's docs
/// pages themselves, so the skill and `docs/` cannot say different things.
const FILES: [(&str, &str); 18] = [
    (
        "SKILL.md",
        include_str!("../skills/factur-x-invoicing/SKILL.md"),
    ),
    (
        "scripts/docs-path.sh",
        include_str!("../skills/factur-x-invoicing/scripts/docs-path.sh"),
    ),
    ("references/llms.txt", include_str!("../docs/llms.txt")),
    ("references/setup.md", include_str!("../docs/setup.md")),
    ("references/issue.md", include_str!("../docs/issue.md")),
    (
        "references/credit-notes-and-deposits.md",
        include_str!("../docs/credit-notes-and-deposits.md"),
    ),
    (
        "references/discounts.md",
        include_str!("../docs/discounts.md"),
    ),
    (
        "references/vat-regimes.md",
        include_str!("../docs/vat-regimes.md"),
    ),
    (
        "references/numbering.md",
        include_str!("../docs/numbering.md"),
    ),
    (
        "references/archive-and-mail.md",
        include_str!("../docs/archive-and-mail.md"),
    ),
    (
        "references/subscriptions.md",
        include_str!("../docs/subscriptions.md"),
    ),
    (
        "references/marketplaces.md",
        include_str!("../docs/marketplaces.md"),
    ),
    (
        "references/platform.md",
        include_str!("../docs/platform.md"),
    ),
    (
        "references/ereporting.md",
        include_str!("../docs/ereporting.md"),
    ),
    (
        "references/statuses.md",
        include_str!("../docs/statuses.md"),
    ),
    ("references/receive.md", include_str!("../docs/receive.md")),
    ("references/testing.md", include_str!("../docs/testing.md")),
    ("references/errors.md", include_str!("../docs/errors.md")),
];

/// Writes the skill under `<base>/.agents/skills/factur-x-invoicing` and returns that folder.
///
/// # Errors
///
/// When the skill is installed already and `force` is not set, or a file cannot be written.
pub(crate) fn install(base: &Path, force: bool) -> laravel::Result<PathBuf> {
    let root = base.join(".agents/skills").join(NAME);
    if root.exists() && !force {
        return Err(laravel::Error::msg(format!(
            "[FX-SKILL-EXISTS] {} existe déjà : relancez avec --force pour le remplacer par la version de ce paquet.",
            root.display()
        )));
    }
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (relative, content) in FILES {
        let path = root.join(relative);
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)?;
        }
        if relative.starts_with("references/") {
            fs::write(&path, rewrite_links(content, crate_dir))?;
        } else {
            fs::write(&path, content)?;
        }
    }
    make_script_executable(&root.join("scripts/docs-path.sh"))?;
    Ok(root)
}

/// Points the repository paths of a docs page (`examples/…`, `CHANGELOG.md`) at the installed
/// crate's sources, since the installed skill has no `examples/` folder beside it.
fn rewrite_links(page: &str, crate_dir: &Path) -> String {
    let dir = crate_dir.display().to_string();
    page.replace("`examples/", &format!("`{dir}/examples/"))
        .replace("`tests/", &format!("`{dir}/tests/"))
        .replace("`CHANGELOG.md", &format!("`{dir}/CHANGELOG.md"))
}

#[cfg(unix)]
fn make_script_executable(path: &Path) -> laravel::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

#[cfg(not(unix))]
#[allow(
    clippy::unnecessary_wraps,
    reason = "same signature as the Unix version"
)]
fn make_script_executable(_path: &Path) -> laravel::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_paths_point_at_the_installed_crate() {
        let page = "Runnable: `examples/issue.rs`. See `testing.md` and `CHANGELOG.md`.";
        let rewritten = rewrite_links(page, Path::new("/crates/facturx-laravel-rust-0.1.0"));
        assert_eq!(
            rewritten,
            "Runnable: `/crates/facturx-laravel-rust-0.1.0/examples/issue.rs`. See `testing.md` and `/crates/facturx-laravel-rust-0.1.0/CHANGELOG.md`."
        );
    }

    #[test]
    fn every_docs_page_is_installed() {
        let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs");
        for entry in std::fs::read_dir(docs).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            let installed = format!("references/{name}");
            assert!(
                FILES.iter().any(|(relative, _)| *relative == installed),
                "docs/{name} is not in the skill"
            );
        }
    }

    #[test]
    fn no_installed_reference_keeps_a_repository_relative_path() {
        let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        for (relative, content) in FILES {
            if relative.starts_with("references/") {
                let rewritten = rewrite_links(content, crate_dir);
                assert!(!rewritten.contains("`examples/"), "{relative}");
                assert!(!rewritten.contains("`tests/"), "{relative}");
            }
        }
    }
}
