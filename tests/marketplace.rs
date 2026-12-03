//! Marketplaces and billing mandates (XP Z12-014, annex A, cases 17a, 19a, 19b): an invoice paid
//! through an intermediary, one a third party issues for the seller, and self-billing.

mod common;

use facturx_laravel_rust::{FacturX, Invoice, Payment};
use rust_decimal::dec;

use common::date;

/// 1 000 at 20 %, paid 1 200 on its date through a marketplace.
fn sold_on_a_marketplace() -> Invoice {
    common::single_line("F-2026-00060", dec!(1000))
        .paid(dec!(1200))
        .due(date("2026-12-02"))
        .payment(Payment::intermediary(
            "Place Exemple SAS",
            Some("333333334"),
        ))
}

#[test]
fn an_invoice_paid_through_a_marketplace_names_it_as_payee() {
    let prepared = common::facturx().prepare(&sold_on_a_marketplace()).unwrap();
    let xml = prepared.xml();

    assert!(xml.contains("<ram:PayeeTradeParty>"), "{xml}");
    assert!(xml.contains("<ram:Name>Place Exemple SAS</ram:Name>"));
    assert!(xml.contains("<ram:ID schemeID=\"0002\">333333334</ram:ID>"));
    assert!(xml.contains("<ram:TypeCode>57</ram:TypeCode>"), "{xml}");
    assert!(xml.contains("<ram:ID>S2</ram:ID>"), "{xml}");
    assert!(xml.contains("<ram:DuePayableAmount>0.00</ram:DuePayableAmount>"));
    assert!(
        prepared
            .view()
            .payment
            .iter()
            .any(|line| line == "Facture acquittée le 02/12/2026 via Place Exemple SAS"),
        "{:?}",
        prepared.view().payment
    );
    common::assert_reads_back_valid(&prepared);
}

#[test]
fn a_marketplace_payment_needs_the_invoice_paid() {
    let unpaid = common::single_line("F-2026-00061", dec!(1000))
        .payment(Payment::intermediary("Place Exemple SAS", None));
    let error = common::facturx().prepare(&unpaid).unwrap_err();
    assert_eq!(error.code(), "FX-PAYMENT");

    let bad_siren = sold_on_a_marketplace().payment(Payment::intermediary(
        "Place Exemple SAS",
        Some("333333333"),
    ));
    assert_eq!(
        common::facturx().prepare(&bad_siren).unwrap_err().code(),
        "FX-PAYMENT"
    );
}

#[test]
fn a_third_party_issues_in_the_name_of_the_seller() {
    let invoice = common::invoice().issued_by("Place Exemple SAS");
    let prepared = common::facturx().prepare(&invoice).unwrap();
    let xml = prepared.xml();

    assert!(xml.contains("<ram:TypeCode>380</ram:TypeCode>"));
    assert!(
        xml.contains(
            "Facture établie par Place Exemple SAS au nom et pour le compte de Atelier Exemple SAS"
        ),
        "{xml}"
    );
    assert!(xml.contains("<ram:SubjectCode>DCL</ram:SubjectCode>"));
    assert!(
        prepared
            .view()
            .mentions
            .iter()
            .any(|m| m.starts_with("Facture établie par Place Exemple SAS")),
        "{:?}",
        prepared.view().mentions
    );
    common::assert_reads_back_valid(&prepared);
}

/// The supplier, as the service's seller: the customer, Globex, issues the invoice for it.
fn for_the_supplier() -> FacturX {
    common::facturx()
}

#[test]
fn a_self_billed_invoice_takes_its_own_type_and_says_so() {
    let prepared = for_the_supplier()
        .prepare(&common::invoice().self_billed())
        .unwrap();
    let xml = prepared.xml();

    assert!(xml.contains("<ram:TypeCode>389</ram:TypeCode>"), "{xml}");
    assert_eq!(prepared.view().title, "Autofacture");
    assert!(xml.contains("Autofacturation : facture établie par Globex SAS au nom et pour le compte de Atelier Exemple SAS"));
    assert!(xml.contains("<ram:SubjectCode>DCL</ram:SubjectCode>"));
    // The supplier receives it at its directory address, its SIREN (BR-FR-22).
    assert!(
        xml.contains("<ram:URIID schemeID=\"0225\">111111118</ram:URIID>"),
        "{xml}"
    );
    assert!(
        prepared
            .view()
            .mentions
            .iter()
            .any(|m| m.starts_with("Autofacturation")),
        "{:?}",
        prepared.view().mentions
    );
    common::assert_reads_back_valid(&prepared);
}

#[test]
fn self_billed_credit_notes_and_deposits_have_their_twins() {
    let credit = for_the_supplier()
        .xml(&common::credit_note().self_billed())
        .unwrap();
    assert!(
        credit.contains("<ram:TypeCode>261</ram:TypeCode>"),
        "{credit}"
    );

    let deposit = for_the_supplier()
        .xml(&common::deposit().self_billed())
        .unwrap();
    assert!(
        deposit.contains("<ram:TypeCode>500</ram:TypeCode>"),
        "{deposit}"
    );
}

#[test]
fn self_billing_has_its_limits() {
    let deposit_credit = Invoice::deposit_credit_note(
        "A-2026-00002",
        date("2026-12-10"),
        common::customer(),
        "FA-2026-00001",
        date("2026-11-15"),
    )
    .nature(facturx_laravel_rust::Nature::Services)
    .line(facturx_laravel_rust::Line::new(
        "Acompte annulé",
        dec!(1),
        dec!(500),
        dec!(20),
    ))
    .self_billed();
    let error = for_the_supplier().prepare(&deposit_credit).unwrap_err();
    assert_eq!(error.code(), "FX-SELF-BILLED");

    let mut to_a_person = common::invoice().self_billed();
    to_a_person.customer = common::person();
    assert_eq!(
        for_the_supplier().prepare(&to_a_person).unwrap_err().code(),
        "FX-SELF-BILLED"
    );

    let both = common::invoice()
        .self_billed()
        .issued_by("Place Exemple SAS");
    assert_eq!(
        for_the_supplier().prepare(&both).unwrap_err().code(),
        "FX-SELF-BILLED"
    );
}
