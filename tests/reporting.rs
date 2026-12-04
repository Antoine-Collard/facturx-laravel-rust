//! E-reporting (flux 10) and life-cycle statuses (CDAR), built from the invoices this crate
//! issues. The official rules run on the same documents in `official_rules.rs`.

mod common;

use facturx_laravel_rust::ereporting::{
    Category, Declarant, PaymentsReport, Sender, TransactionsReport,
};
use facturx_laravel_rust::status::{Received, Status};
use facturx_laravel_rust::{Address, Customer, Exemption, Invoice, Line, Nature};
use rust_decimal::dec;

use common::{SELLER_SIREN, date};

fn prepared(invoice: &Invoice) -> facturx_laravel_rust::en16931::Invoice {
    common::facturx()
        .prepare(invoice)
        .unwrap()
        .invoice()
        .clone()
}

fn transactions() -> TransactionsReport {
    TransactionsReport::new(
        Declarant::seller(SELLER_SIREN, "Atelier Exemple SAS"),
        Sender::new("0042", "Plateforme Exemple"),
        date("2026-12-01"),
        date("2026-12-10"),
    )
    .created_at(date("2026-12-11"), 9 * 3600)
}

fn payments() -> PaymentsReport {
    PaymentsReport::new(
        Declarant::seller(SELLER_SIREN, "Atelier Exemple SAS"),
        Sender::new("0042", "Plateforme Exemple"),
        date("2026-12-01"),
        date("2026-12-31"),
    )
    .created_at(date("2027-01-05"), 9 * 3600)
}

/// 3 × 450 at 20 % and 10 × 12.50 at 5.5 %, to a private person.
fn b2c_sale() -> Invoice {
    let mut sale = common::invoice();
    sale.customer = common::person();
    sale
}

/// Services to a business established in Germany, VAT self-assessed by the buyer.
fn german_sale() -> Invoice {
    Invoice::new(
        "F-2026-00050",
        date("2026-12-03"),
        Customer::foreign_business(
            "Beispiel GmbH",
            Address::new("Hauptstraße 5", "10115", "Berlin").in_country("DE"),
        )
        .vat_number("DE123456789")
        .email("rechnungen@beispiel.example"),
    )
    .nature(Nature::Services)
    .line(Line::new("Audit", dec!(2), dec!(800), dec!(0)))
    .exemption(Exemption::eu_reverse_charge())
}

#[test]
fn a_b2c_sale_is_summed_in_its_day_category_and_rates() {
    let mut report = transactions();
    report.invoice(&prepared(&b2c_sale())).unwrap();
    let xml = report.xml().unwrap();

    assert!(
        xml.contains("<Id>TRX-111111118-20261201-20261210</Id>"),
        "{xml}"
    );
    assert!(xml.contains("<TypeCode>IN</TypeCode>"));
    assert!(xml.contains("<Date>20261202</Date>"));
    assert!(xml.contains("<CategoryCode>TPS1</CategoryCode>"));
    // 1 350 at 20 % and 125 at 5.5 %.
    assert!(
        xml.contains("<TaxExclusiveAmount>1475.00</TaxExclusiveAmount>"),
        "{xml}"
    );
    assert!(xml.contains("<TaxTotal>276.88</TaxTotal>"), "{xml}");
    assert!(xml.contains("<TransactionsCount>1</TransactionsCount>"));
    assert!(xml.contains("<TaxPercent>5.5</TaxPercent>\n        <TaxableAmount>125.00</TaxableAmount>\n        <TaxTotal>6.88</TaxTotal>"), "{xml}");
}

#[test]
fn sales_of_a_day_add_up_and_a_credit_note_takes_off() {
    let mut report = transactions();
    report.invoice(&prepared(&b2c_sale())).unwrap();
    let mut second = b2c_sale();
    second.number = "F-2026-00043".to_owned();
    report.invoice(&prepared(&second)).unwrap();
    let mut refund = common::credit_note();
    refund.customer = common::person();
    refund.issue_date = date("2026-12-02");
    report.invoice(&prepared(&refund)).unwrap();

    let xml = report.xml().unwrap();
    // 2 × 1 350 − 100 at 20 %.
    assert!(xml.contains("<TaxPercent>20</TaxPercent>\n        <TaxableAmount>2600.00</TaxableAmount>\n        <TaxTotal>520.00</TaxTotal>"), "{xml}");
    assert!(
        xml.contains("<TransactionsCount>3</TransactionsCount>"),
        "{xml}"
    );
}

#[test]
fn a_mixed_b2c_sale_is_split_into_goods_and_services() {
    let mixed = b2c_sale().nature(Nature::Mixed);
    let mut report = transactions();
    let error = report.invoice(&prepared(&mixed)).unwrap_err();
    assert_eq!(error.code(), "FX-REPORT-MIXED");

    report
        .mixed_sale(&prepared(&mixed), |line| {
            if line.item.name.as_deref() == Some("Livre blanc imprimé") {
                Nature::Goods
            } else {
                Nature::Services
            }
        })
        .unwrap();
    let xml = report.xml().unwrap();
    assert!(xml.contains("<CategoryCode>TLB1</CategoryCode>\n      <TaxExclusiveAmount>125.00</TaxExclusiveAmount>"), "{xml}");
    assert!(xml.contains("<CategoryCode>TPS1</CategoryCode>\n      <TaxExclusiveAmount>1350.00</TaxExclusiveAmount>"), "{xml}");
}

#[test]
fn an_international_invoice_is_reported_on_its_own() {
    let mut report = transactions();
    report.invoice(&prepared(&german_sale())).unwrap();
    let xml = report.xml().unwrap();

    assert!(xml.contains("<ID>F-2026-00050</ID>"), "{xml}");
    assert!(xml.contains("<TypeID>urn.cpro.gouv.fr:1p0:ereporting</TypeID>"));
    assert!(xml.contains("<CompanyId schemeId=\"0002\">111111118</CompanyId>"));
    assert!(
        xml.contains("<CompanyId schemeId=\"0223\">DE123456789</CompanyId>"),
        "{xml}"
    );
    assert!(xml.contains("<Code>AE</Code>"));
    assert!(xml.contains("<TaxAmount CurrencyCode=\"EUR\">0.00</TaxAmount>"));
    assert!(!xml.contains("<Transactions>"));
}

#[test]
fn a_sale_between_french_businesses_is_e_invoiced_not_reported() {
    let error = transactions()
        .invoice(&prepared(&common::invoice()))
        .map(|_| ())
        .unwrap_err();
    assert_eq!(error.code(), "FX-REPORT-SCOPE");
}

#[test]
fn a_sale_outside_the_period_is_refused() {
    let mut late = b2c_sale();
    late.issue_date = date("2026-12-15");
    let error = transactions()
        .invoice(&prepared(&late))
        .map(|_| ())
        .unwrap_err();
    assert_eq!(error.code(), "FX-REPORT-PERIOD");
}

#[test]
fn day_totals_take_only_french_rates() {
    let mut report = transactions();
    let error = report
        .day_total(
            date("2026-12-02"),
            "EUR",
            Category::Goods,
            dec!(19),
            dec!(100),
            dec!(19),
        )
        .map(|_| ())
        .unwrap_err();
    assert_eq!(error.code(), "FX-REPORT-RATE");
    report
        .day_total(
            date("2026-12-02"),
            "EUR",
            Category::Margin,
            dec!(20),
            dec!(300),
            dec!(60),
        )
        .unwrap();
    assert!(
        report
            .xml()
            .unwrap()
            .contains("<CategoryCode>TMA1</CategoryCode>")
    );
}

#[test]
fn a_day_total_says_how_many_sales_it_gathers() {
    let mut report = transactions();
    report
        .day_total(
            date("2026-12-02"),
            "EUR",
            Category::Goods,
            dec!(20),
            dec!(1000),
            dec!(200),
        )
        .unwrap()
        .day_total(
            date("2026-12-02"),
            "EUR",
            Category::Goods,
            dec!(5.5),
            dec!(100),
            dec!(5.50),
        )
        .unwrap()
        // The Z ticket counts 57 sales; the count is the day's, whatever the rates.
        .day_count(date("2026-12-02"), "eur", Category::Goods, 57)
        .unwrap();
    let xml = report.xml().unwrap();
    assert_eq!(
        xml.matches("<TransactionsCount>57</TransactionsCount>")
            .count(),
        1,
        "{xml}"
    );

    let error = report
        .day_count(date("2027-01-02"), "EUR", Category::Goods, 3)
        .map(|_| ())
        .unwrap_err();
    assert_eq!(error.code(), "FX-REPORT-PERIOD");
}

#[test]
fn the_header_must_be_right() {
    let empty = transactions().xml().unwrap_err();
    assert_eq!(empty.code(), "FX-REPORT-EMPTY");

    let mut bad_platform = TransactionsReport::new(
        Declarant::seller(SELLER_SIREN, "Atelier Exemple SAS"),
        Sender::new("42", "Plateforme Exemple"),
        date("2026-12-01"),
        date("2026-12-10"),
    )
    .created_at(date("2026-12-11"), 0);
    bad_platform.invoice(&prepared(&b2c_sale())).unwrap();
    assert_eq!(bad_platform.xml().unwrap_err().code(), "FX-REPORT-PLATFORM");

    let mut too_early = transactions().created_at(date("2026-12-10"), 0);
    too_early.invoice(&prepared(&b2c_sale())).unwrap();
    assert_eq!(too_early.xml().unwrap_err().code(), "FX-REPORT-PERIOD");

    let mut bad_id = transactions().id("rapport n°1");
    bad_id.invoice(&prepared(&b2c_sale())).unwrap();
    assert_eq!(bad_id.xml().unwrap_err().code(), "FX-REPORT-ID");
}

#[test]
fn a_corrective_report_has_an_id_of_its_own() {
    let mut report = transactions().corrective();
    report.invoice(&prepared(&b2c_sale())).unwrap();
    let xml = report.xml().unwrap();
    assert!(xml.contains("<TypeCode>RE</TypeCode>"));
    assert!(
        xml.contains("<Id>TRX-111111118-20261201-20261210-RE-20261211090000</Id>"),
        "{xml}"
    );
}

#[test]
fn payments_are_reported_per_rate_vat_included() {
    let mut report = payments();
    report
        .sale_paid(&prepared(&b2c_sale()), date("2026-12-05"))
        .unwrap()
        .invoice_payment(
            "F-2026-00050",
            date("2026-12-03"),
            date("2026-12-20"),
            &[(dec!(20), dec!(600))],
        )
        .unwrap();
    let xml = report.xml().unwrap();

    assert!(xml.contains("<PaymentsReport>"));
    assert!(xml.contains("<InvoiceID>F-2026-00050</InvoiceID>"));
    // 1 350 + 270 at 20 %, 125 + 6.88 at 5.5 %.
    assert!(xml.contains("<TaxPercent>20</TaxPercent>\n          <CurrencyCode>EUR</CurrencyCode>\n          <Amount>1620.00</Amount>"), "{xml}");
    assert!(xml.contains("<Amount>131.88</Amount>"), "{xml}");

    let refund = payments()
        .invoice_payment(
            "F-2026-00050",
            date("2026-12-03"),
            date("2026-12-20"),
            &[(dec!(20), dec!(-10))],
        )
        .map(|_| ())
        .unwrap_err();
    assert_eq!(refund.code(), "FX-REPORT-AMOUNT");
}

#[test]
fn a_collected_status_carries_the_amount_per_rate() {
    let invoice = prepared(&common::invoice());
    let xml = Status::collected(&invoice, date("2026-12-10"))
        .unwrap()
        .platform("0042")
        .created_at(date("2026-12-10"), 10 * 3600)
        .xml()
        .unwrap();

    assert!(xml.contains("<ram:ProcessConditionCode>212</ram:ProcessConditionCode>"));
    assert!(
        xml.contains("<ram:ID>CDV-212-F-2026-00042-20261210100000</ram:ID>"),
        "{xml}"
    );
    assert!(xml.contains("<ram:TypeCode>MEN</ram:TypeCode>\n          <ram:ValueAmount currencyID=\"EUR\">1620.00</ram:ValueAmount>\n          <ram:ValuePercent>20.00</ram:ValuePercent>"), "{xml}");
    assert!(xml.contains("<ram:ValueAmount currencyID=\"EUR\">131.88</ram:ValueAmount>"));
    // The seller sets it, the buyer receives it at its directory address.
    assert!(
        xml.contains("<ram:RoleCode>SE</ram:RoleCode>\n    </ram:IssuerTradeParty>"),
        "{xml}"
    );
    assert!(
        xml.contains("<ram:URIID schemeID=\"0225\">222222226</ram:URIID>"),
        "{xml}"
    );
}

#[test]
fn a_refusal_needs_a_known_reason_and_a_comment() {
    let invoice = prepared(&common::invoice());
    let refused = Status::refused(
        &invoice,
        date("2026-12-04"),
        "TX_TVA_ERR",
        "Le livre est à 5,5 %, pas le conseil.",
    )
    .platform("0042")
    .created_at(date("2026-12-04"), 0);
    assert!(refused.is_mandatory());
    let xml = refused.xml().unwrap();
    assert!(xml.contains("<ram:ReasonCode>TX_TVA_ERR</ram:ReasonCode>"));
    assert!(
        xml.contains("<ram:RoleCode>BY</ram:RoleCode>\n    </ram:IssuerTradeParty>"),
        "{xml}"
    );

    let unknown =
        Status::refused(&invoice, date("2026-12-04"), "PAS_CONTENT", "…").platform("0042");
    assert_eq!(unknown.xml().unwrap_err().code(), "FX-STATUS-REASON");
    let silent = Status::refused(&invoice, date("2026-12-04"), "DOUBLON", " ").platform("0042");
    assert_eq!(silent.xml().unwrap_err().code(), "FX-STATUS-REASON");
    let approved = Status::approved(&invoice, date("2026-12-04")).platform("0042");
    assert!(!approved.is_mandatory());
    assert_eq!(
        Status::approved(&invoice, date("2026-12-04"))
            .xml()
            .unwrap_err()
            .code(),
        "FX-STATUS-PLATFORM"
    );
}

#[test]
fn a_received_status_reads_back_what_was_sent() {
    let invoice = prepared(&common::invoice());
    let refused = Status::refused(
        &invoice,
        date("2026-12-04"),
        "TX_TVA_ERR",
        "Le livre est à 5,5 % & le conseil à 20 %.",
    )
    .platform("0042")
    .xml()
    .unwrap();
    let read = Received::read(refused.as_bytes()).unwrap();
    assert_eq!(read.invoice_number, "F-2026-00042");
    assert_eq!(read.code, 210);
    assert!(read.is_refusal());
    assert_eq!(read.label.as_deref(), Some("Refusée"));
    assert_eq!(read.author_role.as_deref(), Some("BY"));
    assert_eq!(read.reason_code.as_deref(), Some("TX_TVA_ERR"));
    assert_eq!(
        read.comment.as_deref(),
        Some("Le livre est à 5,5 % & le conseil à 20 %.")
    );

    let collected = Status::collected(&invoice, date("2026-12-10"))
        .unwrap()
        .platform("0042")
        .xml()
        .unwrap();
    let read = Received::read(collected.as_bytes()).unwrap();
    assert!(read.is_collection());
    assert_eq!(read.author_role.as_deref(), Some("SE"));
    assert_eq!(read.reason_code, None);
}

#[test]
fn a_status_from_another_platform_is_read_whatever_its_prefixes() {
    // As SUPER PDP sends a rejection: other prefixes, a numeric entity.
    let rejected = br#"<?xml version="1.0"?><a:CrossDomainAcknowledgementAndResponse xmlns:a="x" xmlns:b="y">
      <b:ExchangedDocument><b:IssuerTradeParty><b:GlobalID schemeID="0238"></b:GlobalID>
      <b:RoleCode>WK</b:RoleCode></b:IssuerTradeParty></b:ExchangedDocument>
      <b:AcknowledgementDocument><b:ReferenceReferencedDocument>
      <b:IssuerAssignedID>SBX-2026-07624</b:IssuerAssignedID>
      <b:ProcessConditionCode>213</b:ProcessConditionCode><b:ProcessCondition>Rejet&#233;e</b:ProcessCondition>
      <b:SpecifiedDocumentStatus><b:ReasonCode>REJ_SEMAN</b:ReasonCode>
      <b:IncludedNote><b:ContentCode>BR-FR-21_BT-49</b:ContentCode><b:Content>BR-FR-21/BT-49 : le BT-49 doit commencer par le SIREN&#xA;</b:Content></b:IncludedNote>
      </b:SpecifiedDocumentStatus></b:ReferenceReferencedDocument></b:AcknowledgementDocument>
      </a:CrossDomainAcknowledgementAndResponse>"#;
    let read = Received::read(rejected).unwrap();
    assert!(read.is_rejection());
    assert_eq!(read.label.as_deref(), Some("Rejetée"));
    assert_eq!(read.author_role.as_deref(), Some("WK"));
    assert_eq!(read.reason_code.as_deref(), Some("REJ_SEMAN"));
    assert_eq!(
        read.comment.as_deref(),
        Some("BR-FR-21/BT-49 : le BT-49 doit commencer par le SIREN")
    );

    let error = Received::read(b"<Invoice/>").unwrap_err();
    assert_eq!(error.code(), "FX-STATUS-READ");
}
