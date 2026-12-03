//! Documents the package refuses rather than issue them wrong, and the cases it words with care:
//! what a kind of document cannot carry, exemptions, payment, deposits, legal payment terms.

mod common;

use common::{credit_note, customer, date, deposit, draft, facturx, single_line};
use facturx_laravel_rust::{
    Address, CodedNote, Customer, Error, Exemption, FacturX, Invoice, Line, Nature,
};
use rust_decimal::dec;

fn input_error(invoice: &Invoice) -> String {
    match facturx().prepare(invoice).unwrap_err() {
        Error::Input(message) => message,
        other => panic!("expected an input error, got {other}"),
    }
}

fn berlin() -> Address {
    Address::new("Friedrichstraße 10", "10117", "Berlin").in_country("DE")
}

fn muster() -> Customer {
    Customer::foreign_business("Muster GmbH", berlin())
        .vat_number("DE123456789")
        .email("rechnung@muster.example")
}

#[test]
fn a_credit_note_carries_no_payment_nor_due_date_and_only_it_corrects() {
    let paid_note = credit_note().paid(dec!(120));
    let dated_note = credit_note().due(date("2026-12-31"));
    let mut correcting_invoice = single_line("F-2026-0110", dec!(100));
    correcting_invoice.corrects = credit_note().corrects;

    for invoice in [paid_note, dated_note, correcting_invoice] {
        let message = input_error(&invoice);
        assert!(message.starts_with("[FX-KIND]"), "{message}");
    }
}

#[test]
fn an_exemption_needs_its_mention_and_the_operations_it_applies_to() {
    let silent = draft("F-2026-0111")
        .line(Line::new("Travaux", dec!(1), dec!(100), dec!(0)))
        .exemption(Exemption::new("E", " "));
    let services_exported = Invoice::new("F-2026-0112", date("2026-12-02"), muster())
        .nature(Nature::Services)
        .line(Line::new("Conseil", dec!(1), dec!(100), dec!(0)))
        .exemption(Exemption::intra_community())
        .delivered_to(berlin());
    let supply_with_nowhere = Invoice::new("F-2026-0113", date("2026-12-02"), muster())
        .nature(Nature::Goods)
        .line(Line::new("Établi", dec!(1), dec!(100), dec!(0)))
        .exemption(Exemption::intra_community());

    for (invoice, code) in [
        (silent, "[FX-EXEMPTION-REASON]"),
        (services_exported, "[FX-EXEMPTION-NATURE]"),
        (supply_with_nowhere, "[FX-EXEMPTION-DELIVERY]"),
    ] {
        let message = input_error(&invoice);
        assert!(message.starts_with(code), "{message}");
    }
}

#[test]
fn the_franchise_code_is_the_setting_s_not_an_exemption_s() {
    let posing = draft("F-2026-0114")
        .line(Line::new("Conseil", dec!(1), dec!(100), dec!(0)))
        .exemption(Exemption::new("E", "TVA non applicable").code("VATEX-FR-FRANCHISE"));

    let message = input_error(&posing);

    assert!(message.starts_with("[FX-EXEMPTION-CODE]"), "{message}");
}

#[test]
fn a_control_character_that_xml_would_drop_is_refused() {
    let invoice = single_line("F-2026-0115", dec!(100)).note("Merci\u{7}");

    let message = input_error(&invoice);

    assert!(message.starts_with("[FX-TEXT]"), "{message}");
}

#[test]
fn coded_notes_have_a_code_and_one_note_per_code() {
    let twice = single_line("F-2026-0116", dec!(100))
        .coded_note("TXD", "a")
        .coded_note("txd", "b");
    let mut codeless = single_line("F-2026-0117", dec!(100));
    codeless.coded_notes.push(CodedNote {
        subject: " ".to_owned(),
        text: "Texte".to_owned(),
    });

    for invoice in [twice, codeless] {
        let message = input_error(&invoice);
        assert!(message.starts_with("[FX-NOTE-SUBJECT]"), "{message}");
    }
}

#[test]
fn an_invoice_paid_in_full_states_when_it_was_paid() {
    let undated = single_line("F-2026-0118", dec!(100)).paid(dec!(120));

    let message = input_error(&undated);

    assert!(message.starts_with("[FX-PAID-DATE]"), "{message}");
}

#[test]
fn a_document_with_nothing_to_pay_and_no_payment_says_so() {
    // The deposit covers the whole final invoice: nothing was paid on it, nothing is owed.
    let covered = single_line("F-2026-0119", dec!(500)).deducts_deposit(
        "FA-2026-00001",
        date("2026-11-15"),
        dec!(500),
        dec!(20),
    );

    let prepared = facturx().prepare(&covered).unwrap();
    let model = prepared.invoice();

    assert!(model.totals.due.is_zero());
    assert_eq!(
        model.payment_terms.as_deref(),
        Some("Aucun montant à régler")
    );
    assert_eq!(model.due_date, Some(date("2026-12-02")));
    assert!(model.payment.is_none(), "no account to pay into");
    assert!(!prepared.view().paid_in_full);
    common::assert_reads_back_valid(&prepared);
}

#[test]
fn a_partial_payment_is_carried_in_a_pai_note_and_printed_in_the_totals() {
    let partly_paid = single_line("F-2026-0120", dec!(1000)).paid(dec!(360));

    let prepared = facturx().prepare(&partly_paid).unwrap();
    let xml = prepared.xml();

    assert!(
        xml.contains("<ram:SubjectCode>PAI</ram:SubjectCode>"),
        "{xml}"
    );
    assert!(xml.contains("Montant déjà réglé : 360,00"), "{xml}");
    assert!(
        !prepared
            .view()
            .mentions
            .iter()
            .any(|m| m.contains("Montant déjà réglé")),
        "the PDF shows the payment in its totals, not twice"
    );
    assert_eq!(prepared.view().totals.deductions[0].label, "Déjà réglé");
}

#[test]
fn several_deposit_invoices_are_all_named() {
    let last = single_line("F-2026-0121", dec!(1000))
        .deducts_deposit("FA-2026-00001", date("2026-10-15"), dec!(200), dec!(20))
        .deducts_deposit("FA-2026-00002", date("2026-11-15"), dec!(300), dec!(20));

    let prepared = facturx().prepare(&last).unwrap();

    // BG-3 names both, in the XML the PDF carries; each also has its own line.
    let numbers: Vec<&str> = prepared
        .invoice()
        .preceding_invoices
        .iter()
        .map(|p| p.reference.as_str())
        .collect();
    assert_eq!(numbers, ["FA-2026-00001", "FA-2026-00002"]);
    assert_eq!(
        prepared
            .xml()
            .matches("<ram:InvoiceReferencedDocument>")
            .count(),
        2
    );
    let lines: Vec<&str> = prepared
        .view()
        .lines
        .iter()
        .map(|l| l.description.as_str())
        .collect();
    assert!(lines.contains(&"Reprise de l'acompte FA-2026-00001 du 15/10/2026"));
    assert!(lines.contains(&"Reprise de l'acompte FA-2026-00002 du 15/11/2026"));
    assert!(
        !prepared
            .view()
            .mentions
            .iter()
            .any(|m| m.starts_with("Factures d'acompte reprises"))
    );
    // The PDF reads back with both (tests/laravel.rs), and the French CII rules accept the XML
    // (tests/official_rules.rs). The XML alone is read as plain CII against D16B, which allows one
    // BG-3: `en16931-formats` 0.12 refuses the second. The day it reads it, update docs/receive.md.
    let inspection = FacturX::inspect(prepared.xml().as_bytes());
    assert!(
        inspection
            .to_string()
            .contains("duplicate    CrossIndustryInvoice/SupplyChainTradeTransaction/ApplicableHeaderTradeSettlement/InvoiceReferencedDocument"),
        "{inspection}"
    );
}

#[test]
fn the_legal_term_is_reckoned_both_ways_and_a_sector_derogation_lifts_it() {
    // 2026-03-31: 60 days is 2026-05-30; 45 days then the end of the month is 2026-05-31.
    let end_of_march = Invoice::new("F-2026-0122", date("2026-03-31"), customer())
        .nature(Nature::Goods)
        .line(Line::new("Raquettes", dec!(10), dec!(80), dec!(20)));
    let within = end_of_march.clone().due(date("2026-05-31"));
    let beyond = end_of_march.clone().due(date("2026-06-29"));
    let derogation = beyond.clone().derogatory_payment_term();

    assert!(facturx().prepare(&within).is_ok());
    assert!(input_error(&beyond).starts_with("[FX-DUE-DATE-LIMIT]"));
    assert!(facturx().prepare(&derogation).is_ok());
}

#[test]
fn a_deposit_invoice_states_when_the_deposit_was_paid_and_no_date_before() {
    let unpaid = facturx().prepare(&deposit()).unwrap();
    let paid = facturx()
        .prepare(&deposit().paid(dec!(600)).due(date("2026-11-10")))
        .unwrap();

    // Nothing printed while unpaid; the XML keeps the document's date, CII having no empty block.
    assert_eq!(unpaid.view().delivery_date, "");
    assert_eq!(
        unpaid.invoice().delivery.as_ref().and_then(|d| d.date),
        Some(date("2026-11-15"))
    );
    assert_eq!(paid.view().delivery_label, "Acompte versé le");
    assert_eq!(paid.view().delivery_date, "10/11/2026");
    common::assert_reads_back_valid(&unpaid);
    common::assert_reads_back_valid(&paid);
}

#[test]
fn a_line_outside_the_scope_of_vat_prints_no_rate() {
    let no_vat_seller = facturx_laravel_rust::FacturX::new(
        facturx_laravel_rust::Seller {
            vat_number: None,
            ..common::seller()
        },
        common::settings(),
    );
    let mut invoice = draft("F-2026-0123")
        .line(Line::new("Débours", dec!(1), dec!(50), dec!(0)))
        .exemption(Exemption::new("O", "Opération hors du champ de la TVA").code("VATEX-EU-O"));
    invoice.customer.vat_number = None;

    let prepared = no_vat_seller.prepare(&invoice).unwrap();

    assert_eq!(prepared.view().lines[0].vat_rate, "—");
    assert_eq!(prepared.view().vat[0].rate, "Hors champ de la TVA");
}

#[test]
fn a_private_person_is_told_the_late_interest_of_the_civil_code_not_the_business_penalties() {
    let invoice = Invoice::new("F-2026-0125", date("2026-12-02"), common::person())
        .nature(Nature::Services)
        .line(Line::new("Atelier", dec!(1), dec!(80), dec!(20)));

    let mentions = facturx().prepare(&invoice).unwrap().view().mentions.clone();

    assert!(
        mentions
            .iter()
            .any(|m| m.contains("taux légal à compter de la mise en demeure"))
    );
    assert!(!mentions.iter().any(|m| m.contains("trois fois le taux")));
}

#[test]
fn the_franchise_is_shown_as_vat_not_applicable_not_as_an_exemption() {
    let franchise = facturx_laravel_rust::FacturX::new(
        facturx_laravel_rust::Seller {
            vat_number: None,
            ..common::seller()
        },
        facturx_laravel_rust::Settings {
            vat_franchise: true,
            ..facturx_laravel_rust::Settings::default()
        },
    );
    let invoice = draft("F-2026-0126").line(Line::new("Conseil", dec!(1), dec!(100), dec!(0)));

    let prepared = franchise.prepare(&invoice).unwrap();

    assert_eq!(prepared.view().vat[0].rate, "TVA non applicable");
}

#[test]
fn a_credit_note_on_a_deposit_prints_no_service_date() {
    let note = Invoice::deposit_credit_note(
        "A-2026-00004",
        date("2026-12-02"),
        customer(),
        "FA-2026-00001",
        date("2026-11-15"),
    )
    .nature(Nature::Services)
    .line(Line::new(
        "Annulation de l'acompte",
        dec!(1),
        dec!(500),
        dec!(20),
    ));

    let prepared = facturx().prepare(&note).unwrap();

    assert_eq!(prepared.view().delivery_date, "");
    assert_eq!(prepared.view().corrects, "FA-2026-00001 du 15/11/2026");
}

#[test]
fn a_customer_outside_the_directory_is_reached_at_its_e_mail() {
    let without = Invoice::new(
        "F-2026-0127",
        date("2026-12-02"),
        Customer::person(
            "Jeanne Martin",
            Address::new("3 place aux Herbes", "69003", "Lyon"),
        ),
    )
    .nature(Nature::Services)
    .line(Line::new("Atelier", dec!(1), dec!(80), dec!(20)));
    let mut with = without.clone();
    with.customer.email = Some("jeanne.martin@example.com".to_owned());

    assert!(input_error(&without).starts_with("[FX-CUSTOMER-EMAIL]"));
    let xml = facturx().xml(&with).unwrap();
    assert!(
        xml.contains(r#"schemeID="EM">jeanne.martin@example.com<"#),
        "{xml}"
    );
}

#[test]
fn the_mentions_cite_the_cibs_from_2027() {
    let franchise = facturx_laravel_rust::FacturX::new(
        facturx_laravel_rust::Seller {
            vat_number: None,
            ..common::seller()
        },
        facturx_laravel_rust::Settings {
            vat_franchise: true,
            ..facturx_laravel_rust::Settings::default()
        },
    );
    let mentions = |service: &facturx_laravel_rust::FacturX, invoice: &Invoice| {
        service.prepare(invoice).unwrap().view().mentions.clone()
    };
    let in_2026 = draft("F-2026-0128").line(Line::new("Conseil", dec!(1), dec!(100), dec!(0)));
    let in_2027 = Invoice {
        issue_date: date("2027-01-04"),
        ..in_2026.clone()
    };
    let supply = |issue: &str| {
        Invoice::new("F-2027-0129", date(issue), muster())
            .nature(Nature::Goods)
            .line(Line::new("Établi", dec!(1), dec!(100), dec!(0)))
            .exemption(Exemption::intra_community())
            .delivered_to(berlin())
    };

    assert!(
        mentions(&franchise, &in_2026)
            .iter()
            .any(|m| m.contains("art. 293 B du code général des impôts"))
    );
    assert!(
        mentions(&franchise, &in_2027)
            .iter()
            .any(|m| m.contains("art. L. 233-3 du code des impositions sur les biens et services"))
    );
    assert!(
        mentions(&facturx(), &supply("2026-12-02"))
            .iter()
            .any(|m| m.contains("article 262 ter, I du code général des impôts"))
    );
    let in_2027_xml = facturx().xml(&supply("2027-01-04")).unwrap();
    assert!(
        in_2027_xml
            .contains("article L. 213-12, 1° du code des impositions sur les biens et services")
    );
}

#[test]
fn an_address_abroad_needs_no_post_code() {
    let dubai = Address {
        post_code: String::new(),
        ..Address::new("Sheikh Zayed Road 1", "", "Dubai").in_country("AE")
    };
    let invoice = Invoice::new(
        "F-2026-0124",
        date("2026-12-02"),
        Customer::foreign_business("Gulf Trading LLC", dubai).email("accounts@gulf.example"),
    )
    .nature(Nature::Goods)
    .line(Line::new("Établi", dec!(1), dec!(890), dec!(0)))
    .exemption(Exemption::export());

    let prepared = facturx().prepare(&invoice).unwrap();

    assert_eq!(prepared.invoice().buyer.address.post_code, None);
    common::assert_reads_back_valid(&prepared);
}
