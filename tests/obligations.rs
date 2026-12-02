//! What a document must state, and what it may not state, beyond the shape of its XML: nature of
//! the operations, VAT on debits, payment, credit notes on deposits, the seller's mentions.

mod common;

use common::{codes, customer, date, deposit, draft, facturx, person, seller, single_line};
use facturx_laravel_rust::en16931::invoice::Code;
use facturx_laravel_rust::{
    Address, Customer, Error, Exemption, FacturX, Invoice, Line, Nature, Seller, Settings,
};
use rust_decimal::dec;

fn input_error(facturx: &FacturX, invoice: &Invoice) -> String {
    match facturx.prepare(invoice).unwrap_err() {
        Error::Input(message) => message,
        other => panic!("expected an input error, got {other}"),
    }
}

fn on_debits() -> FacturX {
    FacturX::new(
        seller(),
        Settings {
            vat_on_debits: true,
            ..Settings::default()
        },
    )
}

#[test]
fn a_document_that_does_not_say_what_it_sells_is_refused() {
    let invoice = Invoice::new("F-2026-0080", date("2026-12-02"), customer()).line(Line::new(
        "Établi en chêne",
        dec!(1),
        dec!(890),
        dec!(20),
    ));

    let message = input_error(&facturx(), &invoice);

    assert!(message.starts_with("[FX-NATURE]"), "{message}");
    assert!(message.contains("Nature::Goods"), "{message}");
}

#[test]
fn the_nature_sets_the_mention_and_the_billing_framework() {
    let goods = single_line("F-2026-0081", dec!(100)).nature(Nature::Goods);

    let prepared = facturx().prepare(&goods).unwrap();

    assert_eq!(prepared.invoice().business_process.as_deref(), Some("B1"));
    assert!(
        prepared
            .view()
            .mentions
            .contains(&"Nature des opérations : livraisons de biens".to_owned())
    );
    assert_eq!(prepared.view().delivery_label, "Livraison");
}

#[test]
fn vat_on_debits_is_stated_in_the_xml_on_services_only() {
    let services = single_line("F-2026-0082", dec!(100));
    let goods = single_line("F-2026-0083", dec!(100)).nature(Nature::Goods);
    let deposit = deposit();

    let code = |invoice: &Invoice| {
        on_debits()
            .prepare(invoice)
            .unwrap()
            .invoice()
            .vat_point_date_code
            .as_ref()
            .map(Code::as_str)
            .map(str::to_owned)
    };

    // 3 in the model, 5 in CII: VAT due when the invoice is issued.
    assert_eq!(code(&services).as_deref(), Some("3"));
    assert!(
        on_debits()
            .xml(&services)
            .unwrap()
            .contains("<ram:DueDateTypeCode>5</ram:DueDateTypeCode>")
    );
    // Goods owe VAT on delivery, a deposit when it is paid, and so does a credit note on it: none
    // carries the code.
    let deposit_credit_note = Invoice::deposit_credit_note(
        "A-2026-00003",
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
    assert_eq!(code(&goods), None);
    assert_eq!(code(&deposit), None);
    assert_eq!(code(&deposit_credit_note), None);
    // The mention follows the option, on every document (art. 242 nonies A, 11° bis).
    let mention = "Option pour le paiement de la taxe d'après les débits".to_owned();
    for invoice in [&services, &goods] {
        assert!(
            on_debits()
                .prepare(invoice)
                .unwrap()
                .view()
                .mentions
                .contains(&mention)
        );
    }
}

#[test]
fn without_the_option_no_vat_point_code_is_stated() {
    let prepared = facturx()
        .prepare(&single_line("F-2026-0084", dec!(100)))
        .unwrap();

    assert_eq!(prepared.invoice().vat_point_date_code, None);
}

#[test]
fn the_early_payment_discount_is_the_invoice_s_then_the_setting_then_none() {
    let aab = |facturx: &FacturX, invoice: &Invoice| {
        facturx
            .prepare(invoice)
            .unwrap()
            .view()
            .mentions
            .iter()
            .find(|m| m.starts_with("Escompte"))
            .cloned()
            .unwrap()
    };
    let plain = single_line("F-2026-0085", dec!(100));
    let granted = plain
        .clone()
        .early_payment_discount("2 % pour paiement sous 10 jours");
    let configured = FacturX::new(
        seller(),
        Settings {
            early_payment_discount: "1 % sous 8 jours".to_owned(),
            ..Settings::default()
        },
    );

    assert_eq!(
        aab(&facturx(), &plain),
        "Escompte pour paiement anticipé : néant"
    );
    assert_eq!(
        aab(&facturx(), &granted),
        "Escompte pour paiement anticipé : 2 % pour paiement sous 10 jours"
    );
    assert_eq!(
        aab(&configured, &plain),
        "Escompte pour paiement anticipé : 1 % sous 8 jours"
    );
}

#[test]
fn an_invoice_paid_in_full_cannot_be_paid_after_its_date() {
    let later = single_line("F-2026-0086", dec!(100))
        .paid(dec!(120))
        .due(date("2026-12-20"));

    let message = input_error(&facturx(), &later);

    assert!(message.starts_with("[FX-PAID-DATE]"), "{message}");
}

#[test]
fn an_invoice_whose_total_is_zero_is_not_said_to_be_paid() {
    let free = single_line("F-2026-0087", dec!(0));

    let prepared = facturx().prepare(&free).unwrap();

    assert!(!prepared.view().paid_in_full);
    assert_eq!(prepared.invoice().business_process.as_deref(), Some("S1"));
    assert!(
        !prepared
            .invoice()
            .payment_terms
            .as_deref()
            .unwrap_or_default()
            .contains("acquittée")
    );
}

#[test]
fn a_final_invoice_settled_by_its_deposit_and_a_payment_falls_due_on_its_date() {
    // BR-FR-CO-07: only the B2/S2/M2 framework may fall due before the invoice.
    let settled = single_line("F-2026-0088", dec!(1000))
        .deducts_deposit("FA-2026-00001", date("2026-11-15"), dec!(500), dec!(20))
        .paid(dec!(600))
        .due(date("2026-11-30"));

    let prepared = facturx().prepare(&settled).unwrap();

    assert_eq!(prepared.invoice().business_process.as_deref(), Some("S4"));
    assert_eq!(prepared.invoice().due_date, Some(date("2026-12-02")));
    assert_eq!(prepared.view().due_date, "30/11/2026");
    assert!(prepared.view().paid_in_full);
}

#[test]
fn a_credit_note_on_a_deposit_is_of_type_503_in_the_credit_note_series() {
    let note = Invoice::deposit_credit_note(
        "A-2026-00002",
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

    assert_eq!(
        prepared.invoice().type_code.as_ref().unwrap().as_str(),
        "503"
    );
    assert_eq!(prepared.view().title, "Avoir sur acompte");
    assert_eq!(prepared.invoice().due_date, None);
    assert_eq!(
        Settings::default()
            .prefixes
            .of(facturx_laravel_rust::Kind::DepositCreditNote),
        "A"
    );
    common::assert_reads_back_valid(&prepared);
}

#[test]
fn only_a_final_invoice_takes_deposits_back() {
    let note = common::credit_note().deducts_deposit(
        "FA-2026-00001",
        date("2026-11-15"),
        dec!(50),
        dec!(20),
    );

    let message = input_error(&facturx(), &note);

    assert!(message.starts_with("[FX-DEPOSIT-KIND]"), "{message}");
}

#[test]
fn a_reverse_charge_needs_the_seller_s_vat_number() {
    let no_vat = FacturX::new(
        Seller {
            vat_number: None,
            ..seller()
        },
        Settings::default(),
    );

    let error = no_vat
        .prepare(&common::reverse_charge("F-2026-0089"))
        .unwrap_err();

    assert_eq!(codes(&error), ["FR-SELLER-VAT"]);
}

#[test]
fn an_exemption_under_the_franchise_is_refused() {
    let franchise = FacturX::new(
        Seller {
            vat_number: None,
            ..seller()
        },
        Settings {
            vat_franchise: true,
            ..Settings::default()
        },
    );
    let invoice = draft("F-2026-0090")
        .line(Line::new("Conseil", dec!(1), dec!(100), dec!(0)))
        .exemption(Exemption::export());

    let message = input_error(&franchise, &invoice);

    assert!(message.starts_with("[FX-EXEMPTION-UNUSED]"), "{message}");
}

#[test]
fn blank_names_descriptions_and_addresses_are_refused() {
    let nameless = Invoice::new(
        "F-2026-0091",
        date("2026-12-02"),
        Customer::person(" ", Address::new("1 rue", "69003", "Lyon")).email("x@example.com"),
    )
    .nature(Nature::Services)
    .line(Line::new("Conseil", dec!(1), dec!(100), dec!(20)));
    let undescribed =
        single_line("F-2026-0092", dec!(100)).line(Line::new("  ", dec!(1), dec!(10), dec!(20)));
    let streetless = Invoice::new(
        "F-2026-0093",
        date("2026-12-02"),
        Customer::person("Jeanne Martin", Address::new("", "69003", "Lyon"))
            .email("jeanne.martin@example.com"),
    )
    .nature(Nature::Services)
    .line(Line::new("Conseil", dec!(1), dec!(100), dec!(20)));

    for (invoice, code) in [
        (nameless, "[FX-BLANK]"),
        (undescribed, "[FX-BLANK]"),
        (streetless, "[FX-ADDRESS]"),
    ] {
        let message = input_error(&facturx(), &invoice);
        assert!(message.starts_with(code), "{message}");
    }
}

#[test]
fn a_blank_discount_reason_prints_remise() {
    let invoice = single_line("F-2026-0094", dec!(100))
        .discount(facturx_laravel_rust::Discount::percent(dec!(10)).reason(" "));

    let prepared = facturx().prepare(&invoice).unwrap();

    assert_eq!(
        prepared.invoice().allowances[0].reason.as_deref(),
        Some("Remise")
    );
}

#[test]
fn the_register_entry_is_printed_and_carried_with_the_legal_form() {
    let registered = FacturX::new(
        Seller {
            registration: Some("RCS Lyon 111 111 118".to_owned()),
            ..seller()
        },
        Settings::default(),
    );

    let prepared = registered
        .prepare(&single_line("F-2026-0095", dec!(100)))
        .unwrap();

    assert!(
        prepared
            .view()
            .seller
            .legal
            .contains("RCS Lyon 111 111 118")
    );
    assert_eq!(
        prepared
            .invoice()
            .seller
            .additional_legal_information
            .as_deref(),
        Some("SAS au capital de 10 000 € · RCS Lyon 111 111 118")
    );
}

#[test]
fn a_business_customer_cannot_be_given_more_than_the_legal_payment_term() {
    // 2026-12-02: 60 days is 2027-01-31; the end of December plus 45 days is 2027-02-14.
    let within = single_line("F-2026-0097", dec!(100)).due(date("2027-02-14"));
    let beyond = single_line("F-2026-0098", dec!(100)).due(date("2027-02-15"));
    let person_beyond = Invoice::new("F-2026-0099", date("2026-12-02"), person())
        .nature(Nature::Services)
        .line(Line::new("Conseil", dec!(1), dec!(100), dec!(20)))
        .due(date("2027-06-30"));

    assert!(facturx().prepare(&within).is_ok());
    let message = input_error(&facturx(), &beyond);
    assert!(message.starts_with("[FX-DUE-DATE-LIMIT]"), "{message}");
    assert!(message.contains("14/02/2027"), "{message}");
    // The limit binds businesses; a private person may be granted longer.
    assert!(facturx().prepare(&person_beyond).is_ok());
}

#[test]
fn a_coded_note_is_carried_with_its_subject_and_printed() {
    let invoice = single_line("F-2026-0100", dec!(100))
        .coded_note("abu", "Clause de réserve de propriété : les biens restent notre propriété jusqu'au paiement complet.");

    let prepared = facturx().prepare(&invoice).unwrap();

    assert!(
        prepared
            .xml()
            .contains("<ram:SubjectCode>ABU</ram:SubjectCode>")
    );
    assert!(prepared.view().notes[0].starts_with("Clause de réserve"));
}

#[test]
fn a_coded_note_cannot_take_a_code_the_package_writes() {
    let invoice = single_line("F-2026-0101", dec!(100)).coded_note("AAB", "2 % sous 10 jours");

    let message = input_error(&facturx(), &invoice);

    assert!(message.starts_with("[FX-NOTE-SUBJECT]"), "{message}");
}

#[test]
fn a_deposit_taken_back_states_its_gross_price() {
    let last = single_line("F-2026-0102", dec!(1000)).deducts_deposit(
        "FA-2026-00001",
        date("2026-11-15"),
        dec!(300),
        dec!(20),
    );

    let prepared = facturx().prepare(&last).unwrap();

    let taken_back = prepared.invoice().lines.last().unwrap();
    assert_eq!(
        taken_back
            .price
            .gross_price
            .map(|p| p.to_string())
            .as_deref(),
        Some("300")
    );
    common::assert_reads_back_valid(&prepared);
}

#[test]
fn a_discount_that_takes_nothing_off_a_rate_is_not_written() {
    // The first discount uses up the 20 % base; the second has nothing left there.
    let invoice = single_line("F-2026-0103", dec!(100))
        .discount(facturx_laravel_rust::Discount::percent(dec!(100)))
        .discount(facturx_laravel_rust::Discount::percent(dec!(10)));

    let prepared = facturx().prepare(&invoice).unwrap();

    assert_eq!(prepared.invoice().allowances.len(), 1);
}

#[test]
fn blank_dates_in_json_mean_no_date() {
    let invoice: Invoice = serde_json::from_str(
        r#"{
            "number": "F-2026-0104", "issue_date": "2026-12-02", "nature": "services",
            "due_date": "", "delivery": { "date": " " },
            "customer": {
                "name": "Globex SAS", "business": true, "siren": "222222226",
                "address": { "street": "5 avenue des Tilleuls", "post_code": "75011", "city": "Paris" }
            },
            "lines": [{ "description": "Conseil", "quantity": 1, "unit_price": 100, "vat_rate": 20 }]
        }"#,
    )
    .unwrap();

    assert_eq!(invoice.due_date, None);
    assert_eq!(invoice.delivery.unwrap().date, None);

    let wrong = serde_json::from_str::<Invoice>(
        r#"{ "number": "F-1", "issue_date": "2026-12-02", "due_date": "02/12/2026",
             "customer": { "name": "x", "business": false,
                           "address": { "street": "1 rue", "post_code": "69003", "city": "Lyon" } },
             "lines": [] }"#,
    )
    .unwrap_err();
    assert!(wrong.to_string().contains("[FX-DATE]"), "{wrong}");
}

#[test]
fn the_franchise_mention_can_follow_the_law() {
    let franchise = FacturX::new(
        Seller {
            vat_number: None,
            ..seller()
        },
        Settings {
            vat_franchise: true,
            vat_franchise_mention: "TVA non applicable, art. L. 233-3 du CIBS".to_owned(),
            ..Settings::default()
        },
    );
    let invoice = Invoice::new("F-2026-0096", date("2026-12-02"), person())
        .nature(Nature::Services)
        .line(Line::new("Conseil", dec!(1), dec!(100), dec!(0)));

    let prepared = franchise.prepare(&invoice).unwrap();

    assert!(
        prepared
            .view()
            .mentions
            .contains(&"TVA non applicable, art. L. 233-3 du CIBS".to_owned())
    );
    assert!(prepared.xml().contains("art. L. 233-3 du CIBS"));
}
