//! The facts an agent acts on are written once, in the code, and every page repeats them
//! identically: codes, variables, number format, profile, version.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: impl AsRef<Path>) -> String {
    let path = root().join(path);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every `.rs` file under `src`, concatenated.
fn sources() -> String {
    fn walk(dir: &Path, out: &mut String) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push_str(&fs::read_to_string(path).unwrap());
            }
        }
    }
    let mut out = String::new();
    walk(&root().join("src"), &mut out);
    out
}

/// The tokens that start with `prefix` and continue in capitals, digits, dashes and underscores.
fn tokens(text: &str, prefix: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (at, _) in text.match_indices(prefix) {
        let before = text[..at].chars().next_back();
        // `BR-FR-05` names a rule of the BR-FR schematron, not one of our codes.
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')) {
            continue;
        }
        let token: String = text[at..]
            .chars()
            .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
            .collect();
        let token = token.trim_end_matches(['-', '_']);
        if token.len() > prefix.len() {
            found.insert(token.to_owned());
        }
    }
    found
}

#[test]
fn every_error_code_of_the_source_is_documented_and_every_documented_code_exists() {
    let source = sources();
    let page = read("docs/errors.md");
    for prefix in ["FX-", "FR-"] {
        let in_source = tokens(&source, prefix);
        let in_page = tokens(&page, prefix);
        assert_eq!(
            in_source.difference(&in_page).collect::<Vec<_>>(),
            Vec::<&String>::new(),
            "{prefix} codes missing from docs/errors.md"
        );
        assert_eq!(
            in_page.difference(&in_source).collect::<Vec<_>>(),
            Vec::<&String>::new(),
            "{prefix} codes documented but absent from src"
        );
    }
}

#[test]
fn every_environment_variable_is_in_the_readme_and_in_the_setup_page() {
    let config = read("src/config.rs");
    let variables = tokens(&config, "FACTURX_");
    assert!(variables.len() >= 20, "{variables:?}");
    let text = read("docs/setup.md");
    for variable in &variables {
        assert!(
            text.contains(variable.as_str()),
            "docs/setup.md lacks {variable}"
        );
    }
    assert!(
        read("README.md").contains("docs/setup.md"),
        "the README links to the variable table"
    );
}

/// Every file of the README, the docs, the skill and the examples, as `(path, text)`.
fn written_pages() -> Vec<(String, String)> {
    fn walk(dir: &Path, out: &mut Vec<(String, String)>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if let Ok(text) = fs::read_to_string(&path) {
                out.push((path.display().to_string(), text));
            }
        }
    }
    let mut pages = vec![("README.md".to_owned(), read("README.md"))];
    for dir in ["docs", "skills", "examples"] {
        walk(&root().join(dir), &mut pages);
    }
    pages
}

/// Invoice numbers written `-20YY-` and exactly four digits: the old format.
fn four_digit_numbers(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    for at in 0..bytes.len().saturating_sub(10) {
        let window = &bytes[at..at + 10];
        let shape = window[0] == b'-'
            && window[1] == b'2'
            && window[2] == b'0'
            && window[3].is_ascii_digit()
            && window[4].is_ascii_digit()
            && window[5] == b'-'
            && window[6..10].iter().all(u8::is_ascii_digit);
        if shape && !bytes.get(at + 10).is_some_and(u8::is_ascii_digit) {
            found.push(String::from_utf8_lossy(window).into_owned());
        }
    }
    found
}

#[test]
fn no_page_writes_an_invoice_number_with_four_digits() {
    assert_eq!(four_digit_numbers("F-2026-0042 "), ["-2026-0042"]);
    assert_eq!(
        four_digit_numbers("F-2026-00042 2026-12-02"),
        Vec::<String>::new()
    );
    for (path, text) in written_pages() {
        assert!(
            four_digit_numbers(&text).is_empty(),
            "{path}: numbers are F-2026-00042, five digits"
        );
    }
}

#[test]
fn the_index_lists_every_page_with_a_summary_and_names_the_version() {
    let index = read("docs/llms.txt");
    assert!(
        index.starts_with(&format!(
            "# facturx-laravel-rust {}",
            env!("CARGO_PKG_VERSION")
        )),
        "the first line names the version"
    );
    for entry in fs::read_dir(root().join("docs")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if Path::new(&name).extension().is_some_and(|e| e == "md") {
            let line = index
                .lines()
                .find(|l| l.contains(&format!("]({name})")))
                .unwrap_or_else(|| panic!("llms.txt lacks {name}"));
            assert!(
                line.split("):").nth(1).is_some_and(|s| s.trim().len() > 20),
                "{line}"
            );
        }
    }
    assert!(read("CHANGELOG.md").contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn the_skill_is_loadable() {
    let skill = read("skills/factur-x-invoicing/SKILL.md");
    let (frontmatter, _) = skill
        .strip_prefix("---\n")
        .and_then(|s| s.split_once("\n---\n"))
        .expect("YAML frontmatter");
    assert!(frontmatter.contains("name: factur-x-invoicing"));
    let description = frontmatter
        .split_once("description:")
        .expect("a description")
        .1
        .trim();
    assert!(
        description.len() <= 1024,
        "{} characters",
        description.len()
    );
    for word in [
        "Factur-X",
        "factures",
        "avoirs",
        "FX-",
        "facturx-laravel-rust",
    ] {
        assert!(description.contains(word), "the description lacks {word}");
    }
}

#[test]
fn the_shared_facts_read_the_same_everywhere() {
    let pages = [
        "README.md",
        "docs/setup.md",
        "docs/issue.md",
        "skills/factur-x-invoicing/SKILL.md",
    ];
    for page in pages {
        let text = read(page);
        assert!(
            !text.contains("Storage::fake") && !text.contains("Mail::fake"),
            "{page}"
        );
    }
    for page in [
        "README.md",
        "docs/setup.md",
        "skills/factur-x-invoicing/SKILL.md",
    ] {
        assert!(
            read(page).contains("profile EN 16931 only"),
            "{page} must state the profile limit"
        );
    }
    assert!(read("src/lib.rs").contains("profile EN 16931 only"));
    assert!(read("docs/setup.md").contains(&format!("rust-version {}", rust_version())));
}

fn rust_version() -> String {
    read("Cargo.toml")
        .lines()
        .find_map(|l| l.strip_prefix("rust-version = "))
        .expect("rust-version")
        .trim_matches('"')
        .to_owned()
}
