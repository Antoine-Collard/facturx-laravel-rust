//! What a subscription business invoices: a period, a contract, payment by direct debit or card.

mod common;

use common::{assert_reads_back_valid, codes, credit_note, date, seller, settings, single_line};
use facturx_laravel_rust::{Error, FacturX, Invoice, Payment, Seller};
use rust_decimal::dec;

const CREDITOR_ID: &str = "FR72ZZZ123456";
const DEBTOR_IBAN: &str = "FR76 3000 4000 0312 3456 7890 143";

/// A seller who collects by SEPA direct debit.
fn collector() -> FacturX {
    FacturX::new(
        Seller {
            sepa_creditor_id: Some(CREDITOR_ID.to_owned()),
            ..seller()
        },
        settings(),
    )
}

/// A month of subscription, 49 € excluding VAT.
fn subscription() -> Invoice {
    single_line("F-2026-00200", dec!(49))
        .contract("ABO-0007")
        .period(date("2026-12-01"), date("2026-12-31"))
}

fn input_error(facturx: &FacturX, invoice: &Invoice) -> String {
    match facturx.prepare(invoice).unwrap_err() {
        Error::Input(message) => message,
        other => panic!("expected an input error, got {other}"),
    }
}

#[test]
fn a_subscription_states_its_period_and_contract() {
    let prepared = facturx().prepare(&subscription()).unwrap();
    let xml = prepared.xml();

    assert!(xml.contains("<ram:BillingSpecifiedPeriod>"), "{xml}");
    assert!(xml.contains(r#"<udt:DateTimeString format="102">20261201</udt:DateTimeString>"#));
    assert!(xml.contains(r#"<udt:DateTimeString format="102">20261231</udt:DateTimeString>"#));
    assert!(xml.contains("<ram:ContractReferencedDocument>"), "{xml}");
    assert!(xml.contains("ABO-0007"));
    let view = prepared.view();
    assert_eq!(view.period, "du 01/12/2026 au 31/12/2026");
    assert_eq!(view.contract, "ABO-0007");
    // The period stands for the date of service, which is not printed twice.
    assert_eq!(view.delivery_date, "");
    assert_reads_back_valid(&prepared);
}

fn facturx() -> FacturX {
    common::facturx()
}

#[test]
fn a_period_that_ends_before_it_starts_is_refused() {
    let backwards = subscription().period(date("2026-12-31"), date("2026-12-01"));
    assert!(input_error(&facturx(), &backwards).starts_with("[FX-PERIOD]"));
}

#[test]
fn the_years_of_the_period_follow_the_french_rule() {
    let old = subscription().period(date("1999-12-01"), date("2026-12-31"));
    let error = facturx().prepare(&old).unwrap_err();
    assert_eq!(codes(&error), ["FR-DATE"]);
}

#[test]
fn a_direct_debit_names_the_mandate_the_creditor_and_the_account() {
    let invoice = subscription().payment(Payment::direct_debit("MANDAT-0007", DEBTOR_IBAN));
    let prepared = collector().prepare(&invoice).unwrap();
    let xml = prepared.xml();

    assert!(xml.contains("<ram:TypeCode>59</ram:TypeCode>"), "{xml}");
    assert!(xml.contains("<ram:DirectDebitMandateID>MANDAT-0007</ram:DirectDebitMandateID>"));
    assert!(xml.contains("<ram:CreditorReferenceID>FR72ZZZ123456</ram:CreditorReferenceID>"));
    assert!(xml.contains("<ram:IBANID>FR7630004000031234567890143</ram:IBANID>"));
    let payment = &prepared.view().payment;
    assert_eq!(payment[0], "Prélèvement SEPA le 01/01/2027");
    assert_eq!(payment[1], "Prélèvement SEPA sur le compte ···· 0143");
    assert_eq!(payment[2], "Mandat MANDAT-0007");
    assert_eq!(payment[3], "Identifiant créancier SEPA FR72ZZZ123456");
    assert!(!payment.iter().any(|line| line.contains("IBAN FR76")));
    assert_reads_back_valid(&prepared);
}

#[test]
fn a_direct_debit_needs_a_creditor_id_a_mandate_and_a_valid_account() {
    let debit =
        |mandate: &str, iban: &str| subscription().payment(Payment::direct_debit(mandate, iban));
    assert!(
        input_error(&facturx(), &debit("MANDAT-0007", DEBTOR_IBAN)).starts_with("[FX-CREDITOR-ID]")
    );
    assert!(input_error(&collector(), &debit("  ", DEBTOR_IBAN)).starts_with("[FX-MANDATE]"));
    assert!(
        input_error(
            &collector(),
            &debit("MANDAT-0007", "FR76 3000 4000 0312 3456 7890 144")
        )
        .starts_with("[FX-DEBTOR-IBAN]")
    );
}

#[test]
fn an_invoice_paid_in_full_has_nothing_left_to_debit() {
    let paid = subscription()
        .paid(dec!(58.80))
        .due(date("2026-12-02"))
        .payment(Payment::direct_debit("MANDAT-0007", DEBTOR_IBAN));
    assert!(input_error(&collector(), &paid).starts_with("[FX-PAYMENT]"));
}

#[test]
fn a_card_payment_states_the_last_four_digits_only() {
    let paid = subscription()
        .paid(dec!(58.80))
        .due(date("2026-12-01"))
        .payment(Payment::card_ending("4242"));
    let prepared = facturx().prepare(&paid).unwrap();
    let xml = prepared.xml();

    assert!(xml.contains("<ram:TypeCode>48</ram:TypeCode>"), "{xml}");
    assert!(xml.contains("<ram:ID>4242</ram:ID>"), "{xml}");
    assert!(
        prepared
            .view()
            .payment
            .contains(&"Payée par carte bancaire ···· 4242".to_owned()),
        "{:?}",
        prepared.view().payment
    );
    assert_reads_back_valid(&prepared);

    let to_charge = subscription().payment(Payment::card());
    let prepared = facturx().prepare(&to_charge).unwrap();
    assert!(prepared.xml().contains("<ram:TypeCode>48</ram:TypeCode>"));
    assert!(
        prepared
            .view()
            .payment
            .contains(&"Paiement par carte bancaire".to_owned())
    );

    let full_number = subscription().payment(Payment::card_ending("4242424242424242"));
    assert!(input_error(&facturx(), &full_number).starts_with("[FX-CARD]"));
}

#[test]
fn a_transfer_asked_for_needs_the_sellers_account() {
    let no_iban = FacturX::new(
        Seller {
            iban: None,
            ..seller()
        },
        settings(),
    );
    let transfer = subscription().payment(Payment::Transfer);
    assert!(input_error(&no_iban, &transfer).starts_with("[FX-PAYMENT]"));
    // Without a payment method, an invoice without an account still issues, as before.
    assert!(no_iban.prepare(&subscription()).is_ok());
}

#[test]
fn a_credit_note_is_not_paid_by_the_customer() {
    let refund = credit_note().payment(Payment::card());
    assert!(input_error(&facturx(), &refund).starts_with("[FX-KIND]"));
}

#[test]
fn payment_period_and_contract_read_from_json() {
    let invoice: Invoice = serde_json::from_str(
        r#"{
            "number": "F-2026-00201",
            "issue_date": "2026-12-01",
            "nature": "services",
            "customer": {
                "name": "Globex SAS", "business": true, "siren": "222222226",
                "address": { "street": "5 avenue des Tilleuls", "post_code": "75011", "city": "Paris" }
            },
            "lines": [{ "description": "Abonnement", "quantity": 1, "unit_price": 49, "vat_rate": 20 }],
            "contract": "ABO-0007",
            "period": { "start": "2026-12-01", "end": "2026-12-31" },
            "payment": { "method": "direct_debit", "mandate": "MANDAT-0007", "debtor_iban": "FR7630004000031234567890143" }
        }"#,
    )
    .unwrap();

    assert_eq!(
        invoice.payment,
        Some(Payment::direct_debit(
            "MANDAT-0007",
            "FR7630004000031234567890143"
        ))
    );
    assert!(collector().prepare(&invoice).is_ok());

    let card: Payment =
        serde_json::from_str(r#"{ "method": "card", "last_digits": "4242" }"#).unwrap();
    assert_eq!(card, Payment::card_ending("4242"));
    assert!(serde_json::from_str::<Payment>(r#"{ "method": "cheque" }"#).is_err());
}
