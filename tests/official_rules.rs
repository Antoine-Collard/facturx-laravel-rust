//! The official rules of the French flow on received invoices (feature `official-rules`).
//!
//! They must be fetched first (`einvoice-validate rules fetch fr-ctc`, or `laravel facturx:rules`),
//! as the CI does; without them every test is skipped, unless `FACTURX_REQUIRE_RULES` is set.

mod common;

use facturx_laravel_rust::{Official, OfficialReport, OfficialRules};
use laravel::testing::prelude::*;

fn rules() -> Option<OfficialRules> {
    match OfficialRules::load() {
        Ok(rules) => Some(rules),
        Err(e) if std::env::var_os("FACTURX_REQUIRE_RULES").is_some() => panic!("{e}"),
        Err(e) => {
            eprintln!("skipped: {e}");
            None
        }
    }
}

fn report(official: Option<&Official>) -> &OfficialReport {
    match official {
        Some(Official::Ran(report)) => report,
        other => panic!("the rules did not run: {other:?}"),
    }
}

fn xml() -> String {
    common::facturx().xml(&common::invoice()).unwrap()
}

#[test]
fn an_issued_invoice_passes_with_no_finding() {
    let Some(rules) = rules() else { return };
    let inspection = rules.inspect(xml().as_bytes());
    let report = report(inspection.official.as_ref());
    assert_eq!(report.rule_set, "fr-ctc-cii-en16931");
    assert_eq!(report.version, rules.version());
    assert_eq!(rules.version(), "1.4.0.04");
    assert!(report.schema_errors.is_empty(), "{inspection}");
    assert!(report.findings.is_empty(), "{inspection}");
    assert!(inspection.is_acceptable(), "{inspection}");
    assert!(
        inspection
            .to_string()
            .contains("(fr-ctc-cii-en16931 1.4.0.04) : aucune anomalie."),
        "{inspection}"
    );
}

#[test]
fn a_rule_only_the_official_schematron_checks_refuses_the_invoice() {
    let Some(rules) = rules() else { return };
    // The late-penalties mention (note PMD), which the FR-* rules of this crate do not read.
    let xml = xml().replace(">PMD<", ">AAI<");
    let inspection = rules.inspect(xml.as_bytes());
    assert!(inspection.french.is_empty(), "{inspection}");
    let report = report(inspection.official.as_ref());
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.fatal && f.rule.as_deref() == Some("BR-FR-05_BT-22_PMD")),
        "{inspection}"
    );
    assert!(!inspection.is_acceptable(), "{inspection}");
    assert!(
        inspection
            .to_string()
            .contains("[BR-FR-05_BT-22_PMD] bloquant : BR-FR-05/BT-22 : La mention relative aux pénalités de retard (code PMD) est absente."),
        "{inspection}"
    );
}

#[test]
fn a_final_invoice_naming_two_deposits_in_bg_3_passes_the_french_cii_rules() {
    let Some(rules) = rules() else { return };
    let last = common::single_line("F-2026-00121", rust_decimal::dec!(1000))
        .deducts_deposit(
            "FA-2026-00001",
            common::date("2026-10-15"),
            rust_decimal::dec!(200),
            rust_decimal::dec!(20),
        )
        .deducts_deposit(
            "FA-2026-00002",
            common::date("2026-11-15"),
            rust_decimal::dec!(300),
            rust_decimal::dec!(20),
        );
    let xml = common::facturx().xml(&last).unwrap();
    assert_eq!(xml.matches("<ram:InvoiceReferencedDocument>").count(), 2);
    let inspection = rules.inspect(xml.as_bytes());
    let report = report(inspection.official.as_ref());
    assert_eq!(report.rule_set, "fr-ctc-cii-en16931");
    assert!(report.schema_errors.is_empty(), "{inspection}");
    assert!(report.findings.is_empty(), "{inspection}");
}

#[test]
fn an_invoice_from_a_seller_abroad_is_outside_the_french_flow() {
    let Some(rules) = rules() else { return };
    // The seller's address comes first in the document.
    let xml = xml().replacen(">FR<", ">DE<", 1);
    let inspection = rules.inspect(xml.as_bytes());
    assert_eq!(inspection.official, Some(Official::NotApplicable));
}

#[test]
fn a_document_the_rules_cannot_read_is_not_acceptable() {
    let Some(rules) = rules() else { return };
    let inspection = rules.inspect(b"not an invoice");
    assert!(
        matches!(inspection.official, Some(Official::Failed(_))),
        "{inspection}"
    );
    assert!(!inspection.is_acceptable());
}

#[test]
fn a_factur_x_pdf_is_checked_with_the_rules_of_its_profile() {
    let Some(rules) = rules() else { return };
    let app = Application::configure().for_testing("").create();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let pdf = runtime
        .block_on(app.scope(async || common::facturx().pdf(&common::invoice()).await))
        .unwrap();
    let inspection = rules.inspect(pdf.bytes());
    let report = report(inspection.official.as_ref());
    assert_eq!(report.rule_set, "fr-ctc-factur-x-en16931");
    assert!(report.findings.is_empty(), "{inspection}");
    assert!(inspection.is_acceptable(), "{inspection}");
}

#[laravel::test]
async fn the_container_holds_the_rules_and_check_official_runs_them() {
    let Some(_) = rules() else { return };
    let dir = std::env::temp_dir().join(format!("facturx-official-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // Forward slashes: a command line reads a backslash as an escape.
    let base = dir.to_str().unwrap().replace('\\', "/");
    let app = Application::configure()
        .for_testing(&base)
        .with_providers(|providers| {
            providers.add(facturx_laravel_rust::FacturXServiceProvider);
        })
        .create();

    let rules = app.resolve::<OfficialRules>().await;
    assert_eq!(rules.version(), "1.4.0.04");

    let good = format!("{base}/good.xml");
    std::fs::write(&good, xml()).unwrap();
    app.command(&format!("facturx:check --official {good}"))
        .await
        .assert_successful();

    // Passes the FR-* rules alone, fails the official ones.
    let bad = format!("{base}/bad.xml");
    std::fs::write(&bad, xml().replace(">PMD<", ">AAI<")).unwrap();
    app.command(&format!("facturx:check {bad}"))
        .await
        .assert_successful();
    app.command(&format!("facturx:check --official {bad}"))
        .await
        .assert_failed();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_e_reporting_file_and_a_status_pass_their_rules() {
    use facturx_laravel_rust::ereporting::{Declarant, Sender, TransactionsReport};
    use facturx_laravel_rust::status::Status;

    let Some(rules) = rules() else { return };
    let facturx = common::facturx();
    let mut sale = common::invoice();
    sale.customer = common::person();
    let mut report = TransactionsReport::new(
        Declarant::seller(common::SELLER_SIREN, "Atelier Exemple SAS"),
        Sender::new("0042", "Plateforme Exemple"),
        common::date("2026-12-01"),
        common::date("2026-12-10"),
    )
    .created_at(common::date("2026-12-11"), 0);
    report
        .invoice(facturx.prepare(&sale).unwrap().invoice())
        .unwrap();
    let flux10 = rules.check(report.xml().unwrap().as_bytes());
    let flux10 = report_of(&flux10);
    assert_eq!(flux10.rule_set, "fr-ctc-flux10");
    assert!(flux10.findings.is_empty(), "{flux10:?}");

    let invoice = facturx.prepare(&common::invoice()).unwrap();
    let status = Status::collected(invoice.invoice(), common::date("2026-12-20"))
        .unwrap()
        .platform("0042")
        .created_at(common::date("2026-12-20"), 0);
    let cdar = rules.check(status.xml().unwrap().as_bytes());
    let cdar = report_of(&cdar);
    assert_eq!(cdar.rule_set, "fr-ctc-cdar");
    assert!(
        cdar.findings.is_empty() && cdar.schema_errors.is_empty(),
        "{cdar:?}"
    );

    // The rules do refuse: a status without its amounts.
    let broken = status
        .xml()
        .unwrap()
        .replace("<ram:TypeCode>MEN</ram:TypeCode>", "");
    let broken = rules.check(broken.as_bytes());
    assert!(
        report_of(&broken).findings.iter().any(|f| f.fatal),
        "{broken:?}"
    );
}

fn report_of(official: &Official) -> &OfficialReport {
    report(Some(official))
}

#[test]
fn a_missing_cache_names_the_command_that_fills_it() {
    let empty = std::env::temp_dir().join(format!("facturx-no-rules-{}", std::process::id()));
    let error = OfficialRules::load_from(&empty).unwrap_err();
    assert_eq!(error.code(), "FX-RULES-MISSING");
    assert!(
        error.to_string().contains("laravel facturx:rules"),
        "{error}"
    );
}
