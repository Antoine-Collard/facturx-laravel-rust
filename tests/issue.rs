//! Issuing invoices without an application: mapping, French rules, EN 16931.

mod common;

use common::{
    assert_reads_back_valid, codes, credit_note, date, deposit, draft, facturx, invoice, person,
    reverse_charge, seller, settings, single_line,
};
use facturx_laravel_rust::en16931_formats::Recommendation;
use facturx_laravel_rust::french::{is_franchise, registered_siren};
use facturx_laravel_rust::{
    Address, Customer, Discount, Error, Exemption, FacturX, Invoice, Line, Nature, Seller, Settings,
};
use rust_decimal::dec;

const CUSTOMER_SIREN_ID: &str = r#"<ram:ID schemeID="0002">222222226</ram:ID>"#;

fn franchise() -> FacturX {
    let micro = Seller {
        vat_number: None,
        ..seller()
    };
    FacturX::new(
        micro,
        Settings {
            vat_franchise: true,
            vat_on_debits: true,
            ..Settings::default()
        },
    )
}

fn untaxed() -> Invoice {
    draft("F-2026-0046")
        .line(Line::new("Accompagnement stratégique", dec!(3), dec!(450), dec!(0)).unit("DAY"))
}

fn zero_rated(number: &str, exemption: Exemption) -> Invoice {
    draft(number)
        .line(Line::new("Travaux", dec!(1), dec!(5000), dec!(0)))
        .exemption(exemption)
}

fn berlin() -> Address {
    Address::new("Friedrichstraße 10", "10117", "Berlin").in_country("DE")
}

fn intra_community_supply() -> Invoice {
    Invoice::new(
        "F-2026-0047",
        date("2026-12-02"),
        Customer::foreign_business("Muster GmbH", berlin())
            .vat_number("DE123456789")
            .email("rechnung@muster.example"),
    )
    .line(Line::new(
        "Livre blanc imprimé",
        dec!(200),
        dec!(12.5),
        dec!(0),
    ))
    .nature(Nature::Goods)
    .exemption(Exemption::intra_community())
    .purchase_order("BC-7781")
    .buyer_reference("REF-ACME")
    .delivered_to(berlin())
    .delivered_on(date("2026-11-28"))
}

fn input_error(invoice: &Invoice) -> String {
    match facturx().prepare(invoice).unwrap_err() {
        Error::Input(message) => message,
        other => panic!("expected an input error, got {other}"),
    }
}

#[test]
fn every_input_error_starts_with_its_code() {
    let both = Discount {
        amount: Some(dec!(5)),
        ..Discount::percent(dec!(10))
    };
    let cases = [
        ("FX-NO-LINES", draft("F-2026-0050")),
        (
            "FX-VAT-RANGE",
            draft("F-2026-0051").line(Line::new("Conseil", dec!(1), dec!(100), dec!(120))),
        ),
        (
            "FX-VAT-NO-EXEMPTION",
            draft("F-2026-0052").line(Line::new("Conseil", dec!(1), dec!(100), dec!(0))),
        ),
        (
            "FX-EXEMPTION-CATEGORY",
            zero_rated("F-2026-0053", Exemption::new("Z", "Mention")),
        ),
        (
            "FX-PAID",
            single_line("F-2026-0054", dec!(100)).paid(dec!(0)),
        ),
        (
            "FX-PAID-EXCEEDS",
            single_line("F-2026-0055", dec!(100)).paid(dec!(500)),
        ),
        (
            "FX-DISCOUNT-SHAPE",
            single_line("F-2026-0056", dec!(100)).discount(both),
        ),
    ];

    for (code, invoice) in cases {
        let message = input_error(&invoice);
        assert!(message.starts_with(&format!("[{code}] ")), "{message}");
        assert_eq!(Error::Input(message).code(), code);
    }
}

#[test]
fn a_french_finding_carries_its_code_and_an_a_faire_line() {
    let buyer = Customer::business(
        "Acme SAS",
        "123456789",
        Address::new("1 rue de la Paix", "75002", "Paris"),
    );
    let invoice = Invoice::new("F-2026-0060", date("2026-12-02"), buyer)
        .nature(Nature::Services)
        .line(Line::new("Conseil", dec!(1), dec!(100), dec!(20)));

    let error = facturx().prepare(&invoice).unwrap_err();
    let message = error.to_string();

    assert!(message.starts_with("[FX-FRENCH] "), "{message}");
    assert!(message.contains("[FR-BUYER-SIREN]"), "{message}");
    assert!(
        message.contains("\n    À faire : Donnez au client"),
        "{message}"
    );
    assert_eq!(error.code(), "FX-FRENCH");
}

#[test]
fn the_code_of_an_error_is_its_leading_bracket() {
    assert_eq!(
        Error::Template("[FX-TEMPLATE-MISSING] Le gabarit x".to_owned()).code(),
        "FX-TEMPLATE-MISSING"
    );
    assert_eq!(Error::Input("sans code".to_owned()).code(), "FX-INPUT");
    assert_eq!(Error::En16931("rapport".to_owned()).code(), "FX-EN16931");
}

fn french_codes(xml: &str) -> Vec<&'static str> {
    FacturX::inspect(xml.as_bytes())
        .french
        .iter()
        .map(|issue| issue.code)
        .collect()
}

#[test]
fn an_invoice_passes_en_16931_with_totals_computed_per_rate() {
    let prepared = facturx().prepare(&invoice()).unwrap();
    let model = prepared.invoice();

    assert_eq!(model.totals.taxable_total.to_string(), "1475.00");
    assert_eq!(model.totals.vat_total.unwrap().to_string(), "276.88");
    assert_eq!(model.totals.gross_total.to_string(), "1751.88");
    assert_eq!(model.vat_breakdown.len(), 2);
    assert_eq!(
        model.due_date,
        Some(date("2027-01-01")),
        "30 days by default"
    );

    let view = prepared.view();
    assert_eq!(view.totals.gross, "1\u{a0}751,88\u{a0}€");
    assert_eq!(view.lines[0].quantity, "3\u{a0}j");
    assert_eq!(view.due_date, "01/01/2027");
}

#[test]
fn the_xml_carries_the_french_identifiers_and_mentions() {
    let xml = facturx().xml(&invoice()).unwrap();

    assert!(
        xml.contains("urn:cen.eu:en16931:2017"),
        "the EN 16931 profile"
    );
    assert!(
        xml.contains(r#"<ram:ID schemeID="0002">111111118</ram:ID>"#),
        "the seller's SIREN: {xml}"
    );
    assert!(
        xml.contains(r#"schemeID="0009">11111111800019<"#),
        "the seller's SIRET"
    );
    assert!(xml.contains("FR44111111118"), "the seller's VAT number");
    assert!(xml.contains(CUSTOMER_SIREN_ID), "the customer's SIREN");
    assert!(xml.contains("<ram:SubjectCode>PMT</ram:SubjectCode>"));
    assert!(xml.contains("40 €"));
    assert!(xml.contains("Nature des opérations : prestations de services"));
    assert!(xml.contains("FR7630006000011234567890189"), "the IBAN");
}

#[test]
fn a_business_customer_without_a_siren_is_refused() {
    let mut no_siren = invoice();
    no_siren.customer.siren = None;

    let error = facturx().prepare(&no_siren).unwrap_err();

    assert_eq!(codes(&error), ["FR-BUYER-SIREN"]);
    assert!(error.to_string().contains("SIREN du client"), "{error}");
}

#[test]
fn a_private_customer_needs_no_siren_and_owes_no_recovery_indemnity() {
    let invoice = Invoice::new("F-2026-0043", date("2026-12-02"), person())
        .nature(Nature::Services)
        .line(Line::new("Atelier découverte", dec!(1), dec!(80), dec!(20)));

    let xml = facturx().xml(&invoice).unwrap();

    assert!(!xml.contains("40 €"));
    // BR-FR-05 still wants a PMT note: it says the indemnity does not apply.
    assert!(xml.contains("<ram:SubjectCode>PMT</ram:SubjectCode>"));
    assert!(xml.contains("sans objet"));
}

#[test]
fn a_seller_siren_with_a_wrong_check_digit_is_refused_with_what_depends_on_it() {
    let wrong = Seller {
        siren: "732829321".to_owned(),
        ..seller()
    };

    let error = FacturX::new(wrong, settings())
        .prepare(&invoice())
        .unwrap_err();

    // The SIRET and the VAT number no longer match the SIREN either.
    assert_eq!(
        codes(&error),
        ["FR-SELLER-SIREN", "FR-SELLER-SIRET", "FR-SELLER-VAT"]
    );
}

#[test]
fn the_vat_number_of_another_company_is_refused() {
    let other = Seller {
        vat_number: Some("FR46222222226".to_owned()),
        ..seller()
    };

    let error = FacturX::new(other, settings())
        .prepare(&invoice())
        .unwrap_err();

    assert_eq!(codes(&error), ["FR-SELLER-VAT"]);
    assert!(error.to_string().contains("ne correspond pas"), "{error}");
}

#[test]
fn a_vat_number_with_a_wrong_key_is_refused() {
    let bad_key = Seller {
        vat_number: Some("FR00111111118".to_owned()),
        ..seller()
    };

    let error = FacturX::new(bad_key, settings())
        .prepare(&invoice())
        .unwrap_err();

    assert_eq!(codes(&error), ["FR-SELLER-VAT"]);
    assert!(error.to_string().contains("clé invalide"), "{error}");
}

#[test]
fn under_the_franchise_a_line_with_vat_is_refused_rather_than_silently_untaxed() {
    let message = match franchise().prepare(&invoice()).unwrap_err() {
        Error::Input(message) => message,
        other => panic!("expected an input error, got {other}"),
    };

    assert!(message.contains("293 B"), "{message}");
    assert!(message.contains("ligne 1"), "{message}");
}

#[test]
fn the_vat_franchise_charges_no_vat_and_prints_article_293_b() {
    let prepared = franchise().prepare(&untaxed()).unwrap();
    let mentions = &prepared.view().mentions;

    assert!(
        !mentions.iter().any(|m| m.contains("débits")),
        "no VAT, so no VAT on debits"
    );
    assert!(mentions.iter().any(|m| m.contains("art. 293 B")));
    assert_eq!(
        prepared.invoice().totals.vat_total.unwrap().to_string(),
        "0.00"
    );
    assert_eq!(prepared.invoice().totals.gross_total.to_string(), "1350.00");
    assert!(prepared.xml().contains("VATEX-FR-FRANCHISE"));
}

#[test]
fn without_the_franchise_the_seller_needs_a_vat_number() {
    let no_vat = Seller {
        vat_number: None,
        ..seller()
    };

    let error = FacturX::new(no_vat, settings())
        .prepare(&invoice())
        .unwrap_err();

    assert_eq!(codes(&error), ["FR-SELLER-VAT"]);
}

#[test]
fn a_franchise_is_recognised_on_receipt_by_its_mention_alone() {
    let xml = franchise().xml(&untaxed()).unwrap().replace(
        "<ram:ExemptionReasonCode>VATEX-FR-FRANCHISE</ram:ExemptionReasonCode>",
        "",
    );
    assert!(!xml.contains("VATEX-FR-FRANCHISE"), "the code was removed");

    let inspection = FacturX::inspect(xml.as_bytes());

    let read = inspection.invoice().expect("the invoice is read");
    assert!(is_franchise(read), "{inspection}");
    assert!(
        !inspection.french.iter().any(|i| i.code == "FR-SELLER-VAT"),
        "{inspection}"
    );
}

/// Outside the franchise, a seller with no VAT number may still issue an exempt invoice: the VAT
/// number is required only when VAT is charged.
#[test]
fn an_exempt_invoice_of_a_seller_without_vat_number_is_not_flagged() {
    let xml = franchise()
        .xml(&untaxed())
        .unwrap()
        .replace(
            "<ram:ExemptionReasonCode>VATEX-FR-FRANCHISE</ram:ExemptionReasonCode>",
            "",
        )
        .replace("293 B", "293 C");

    let inspection = FacturX::inspect(xml.as_bytes());

    let read = inspection.invoice().expect("the invoice is read");
    assert!(!is_franchise(read), "{inspection}");
    assert!(
        !inspection.french.iter().any(|i| i.code == "FR-SELLER-VAT"),
        "{inspection}"
    );
}

#[test]
fn a_zero_rate_needs_an_exemption() {
    let zero = draft("F-2026-0044").line(Line::new(
        "Travaux de gros œuvre",
        dec!(1),
        dec!(5000),
        dec!(0),
    ));

    let message = input_error(&zero);
    assert!(message.contains("demande une exonération"), "{message}");

    let prepared = facturx()
        .prepare(&zero.exemption(Exemption::reverse_charge()))
        .unwrap();
    assert_eq!(prepared.invoice().vat_breakdown[0].category.as_str(), "AE");
    assert!(
        prepared
            .view()
            .mentions
            .contains(&"Autoliquidation".to_owned())
    );
}

#[test]
fn a_deposit_is_deducted_from_the_amount_due() {
    let prepared = facturx().prepare(&invoice().paid(dec!(500))).unwrap();

    assert_eq!(prepared.invoice().totals.due.to_string(), "1251.88");
    assert_eq!(prepared.view().totals.paid, "500,00\u{a0}€");
}

#[test]
fn a_credit_note_names_the_invoice_it_corrects() {
    let prepared = facturx().prepare(&credit_note()).unwrap();

    assert_eq!(
        prepared.invoice().type_code.as_ref().unwrap().as_str(),
        "381"
    );
    assert_eq!(prepared.view().title, "Avoir");
    assert_eq!(prepared.view().corrects, "F-2026-00042 du 02/12/2026");

    // The customer is owed the amount: no due date and no account to pay into.
    assert_eq!(prepared.invoice().due_date, None);
    assert!(prepared.invoice().payment.is_none());
    assert_eq!(prepared.view().payment, Vec::<String>::new());
    assert_eq!(prepared.view().totals.due_label, "Montant de l'avoir");
    // BR-FR-05 still wants the PMT, PMD and AAB notes on every document of the B2B flow.
    let xml = prepared.xml();
    for code in ["PMT", "PMD", "AAB"] {
        assert!(
            xml.contains(&format!("<ram:SubjectCode>{code}</ram:SubjectCode>")),
            "{code}"
        );
    }
    assert_reads_back_valid(&prepared);
}

#[test]
fn an_exemption_no_line_uses_is_refused_rather_than_ignored() {
    // Every line taxed: the reverse charge the caller asked for would not happen.
    let unused = invoice().exemption(Exemption::reverse_charge());

    let message = input_error(&unused);

    assert!(message.starts_with("[FX-EXEMPTION-UNUSED]"), "{message}");
}

#[test]
fn an_exemption_code_factur_x_does_not_list_is_refused() {
    let spanish = zero_rated(
        "F-2026-0072",
        Exemption::new("E", "Exonéré").code("VATEX-ES-IVA20"),
    );

    let message = input_error(&spanish);

    assert!(message.starts_with("[FX-EXEMPTION-CODE]"), "{message}");
}

#[test]
fn the_totals_of_a_prepared_invoice_read_as_decimals() {
    let prepared = facturx().prepare(&invoice()).unwrap();
    let totals = &prepared.invoice().totals;

    assert_eq!(totals.taxable_total.into_decimal(), dec!(1475.00));
    assert_eq!(
        totals
            .vat_total
            .map(facturx_laravel_rust::en16931::InvoiceAmount::into_decimal),
        Some(dec!(276.88))
    );
    assert_eq!(totals.gross_total.into_decimal(), dec!(1751.88));
    assert_eq!(totals.due.into_decimal(), dec!(1751.88));
}

#[test]
fn a_foreign_business_customer_needs_no_siren_and_one_exemption_covers_the_invoice() {
    let customer = Customer::foreign_business("Muster GmbH", berlin())
        .vat_number("DE123456789")
        .email("rechnung@muster.example");
    let invoice = Invoice::new("F-2026-00048", date("2026-12-02"), customer)
        .nature(Nature::Services)
        .line(Line::new("Conseil", dec!(2), dec!(450), dec!(0)))
        .exemption(Exemption::eu_reverse_charge());

    let prepared = facturx().prepare(&invoice).unwrap();

    let row = &prepared.invoice().vat_breakdown[0];
    assert_eq!(row.category.as_str(), "AE");
    assert_eq!(
        row.exemption_reason_code
            .as_ref()
            .map(facturx_laravel_rust::en16931::invoice::Code::as_str),
        Some("VATEX-EU-AE")
    );
}

#[test]
fn an_intra_community_supply_is_exempt_and_shown_as_such() {
    let prepared = facturx().prepare(&intra_community_supply()).unwrap();

    assert_eq!(prepared.invoice().vat_breakdown[0].category.as_str(), "K");
    assert_eq!(prepared.view().vat[0].rate, "Exonéré");
}

#[test]
fn an_intra_community_supply_names_where_and_when_it_was_delivered() {
    let xml = facturx().xml(&intra_community_supply()).unwrap();

    let inspection = FacturX::inspect(xml.as_bytes());
    let read = inspection.invoice().expect("the invoice is read");
    let delivery = read.delivery.as_ref().expect("a delivery");
    let address = delivery.address.as_ref().expect("a delivery address");
    assert_eq!(address.line1.as_deref(), Some("Friedrichstraße 10"));
    assert_eq!(address.city.as_deref(), Some("Berlin"));
    assert_eq!(address.country.as_ref().unwrap().as_str(), "DE");
    assert_eq!(delivery.date, Some(date("2026-11-28")));
    assert_eq!(
        read.purchase_order_reference.as_ref().unwrap().as_str(),
        "BC-7781"
    );
    assert_eq!(read.buyer_reference.as_deref(), Some("REF-ACME"));
}

#[test]
fn the_delivery_and_the_purchase_order_reach_the_view() {
    let prepared = facturx().prepare(&intra_community_supply()).unwrap();
    let view = prepared.view();

    assert_eq!(view.delivery, ["Friedrichstraße 10", "10117 Berlin", "DE"]);
    assert_eq!(view.delivery_date, "28/11/2026");
    assert_eq!(view.purchase_order, "BC-7781");
}

#[test]
fn a_reverse_charge_is_shown_as_such_not_as_an_exemption() {
    let prepared = facturx().prepare(&reverse_charge("F-2026-00048")).unwrap();

    assert_eq!(prepared.view().vat[0].rate, "Autoliquidation");
}

#[test]
fn an_amount_too_large_to_compute_is_an_error_not_a_panic() {
    let huge = draft("F-2026-0049").line(Line::new(
        "x",
        facturx_laravel_rust::Decimal::MAX,
        dec!(2),
        dec!(20),
    ));

    let message = input_error(&huge);

    assert!(message.contains("ligne 1"), "{message}");
    assert!(message.contains("trop grand"), "{message}");
}

#[test]
fn blank_fields_from_a_form_do_not_count_as_values() {
    let mut blank = Invoice::new("F-2026-0050", date("2026-12-02"), person())
        .nature(Nature::Services)
        .line(Line::new("Atelier découverte", dec!(1), dec!(80), dec!(20)));
    blank.customer.siren = Some(String::new());
    blank.customer.vat_number = Some(" ".to_owned());

    assert!(facturx().prepare(&blank).is_ok());
}

#[test]
fn a_received_invoice_with_its_siret_as_legal_registration_is_understood() {
    let xml = facturx().xml(&invoice()).unwrap().replace(
        CUSTOMER_SIREN_ID,
        r#"<ram:ID schemeID="0009">22222222600011</ram:ID>"#,
    );
    assert!(xml.contains("22222222600011"), "the replacement happened");

    let inspection = FacturX::inspect(xml.as_bytes());

    let read = inspection.invoice().expect("the invoice is read");
    assert_eq!(registered_siren(&read.buyer).as_deref(), Some("222222226"));
    assert!(
        !inspection.french.iter().any(|i| i.code == "FR-BUYER-SIREN"),
        "{inspection}"
    );
}

#[test]
fn a_siret_of_an_invalid_siren_as_legal_registration_is_flagged() {
    let xml = facturx().xml(&invoice()).unwrap().replace(
        CUSTOMER_SIREN_ID,
        r#"<ram:ID schemeID="0009">44306184200013</ram:ID>"#,
    );

    let inspection = FacturX::inspect(xml.as_bytes());

    let read = inspection.invoice().expect("the invoice is read");
    assert_eq!(registered_siren(&read.buyer).as_deref(), Some("443061842"));
    assert!(
        inspection.french.iter().any(|i| i.code == "FR-BUYER-SIREN"),
        "{inspection}"
    );
}

#[test]
fn an_issued_xml_reads_back_as_an_acceptable_invoice() {
    let xml = facturx().xml(&invoice()).unwrap();

    let inspection = FacturX::inspect(xml.as_bytes());

    assert_eq!(
        inspection.received.recommendation,
        Recommendation::Accept,
        "{inspection}"
    );
    assert!(inspection.is_acceptable(), "{inspection}");
    let read = inspection.into_result().expect("acceptable");
    assert_eq!(read.number.as_deref(), Some("F-2026-00042"));
}

#[test]
fn every_kind_of_invoice_reads_back_acceptable() {
    let paid = invoice().paid(dec!(500));
    let paid_in_full = invoice().paid(dec!(1751.88)).due(date("2026-12-02"));
    let cases: [(&str, FacturX, Invoice); 8] = [
        ("base", facturx(), invoice()),
        ("franchise", franchise(), untaxed()),
        ("reverse charge", facturx(), reverse_charge("F-2026-00048")),
        ("intra-community", facturx(), intra_community_supply()),
        ("deposit", facturx(), deposit()),
        ("credit note", facturx(), credit_note()),
        ("paid", facturx(), paid),
        ("paid in full", facturx(), paid_in_full),
    ];

    for (name, service, invoice) in cases {
        let prepared = service
            .prepare(&invoice)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let inspection = FacturX::inspect(prepared.xml().as_bytes());
        assert!(inspection.is_acceptable(), "{name}: {inspection}");
    }
}

#[test]
fn an_invoice_paid_in_full_asks_for_nothing() {
    let prepared = facturx()
        .prepare(&invoice().paid(dec!(1751.88)).due(date("2026-12-02")))
        .unwrap();
    let model = prepared.invoice();

    assert!(model.totals.due.is_zero());
    assert!(
        model
            .business_process
            .as_deref()
            .is_some_and(|b| b.ends_with('2')),
        "BT-23 is B2, S2 or M2: {:?}",
        model.business_process
    );
    // BR-FR-CO-09: the due date is the date of payment, which must be given.
    assert_eq!(model.due_date, Some(date("2026-12-02")));
    assert!(model.payment.is_none(), "no account to pay into");
    assert_eq!(
        model.payment_terms.as_deref(),
        Some("Facture acquittée le 02/12/2026")
    );
    assert!(prepared.view().paid_in_full);
    assert_eq!(prepared.view().due_date, "02/12/2026");
}

#[test]
fn an_invoice_paid_before_it_is_issued_gives_the_date_of_payment() {
    let paid = invoice().paid(dec!(1751.88)).due(date("2026-11-20"));

    let prepared = facturx().prepare(&paid).unwrap();

    assert_eq!(prepared.invoice().due_date, Some(date("2026-11-20")));
    assert_eq!(
        prepared.invoice().payment_terms.as_deref(),
        Some("Facture acquittée le 20/11/2026")
    );
}

#[test]
fn an_invoice_in_another_currency_needs_its_exchange_rate() {
    let error = facturx().prepare(&invoice().currency("USD")).unwrap_err();
    assert_eq!(error.code(), "FX-EXCHANGE-RATE");
    assert!(error.to_string().contains(".exchange_rate("), "{error}");
}

#[test]
fn a_credit_note_without_the_date_of_the_corrected_invoice_is_refused() {
    let mut note = credit_note();
    note.corrects.as_mut().unwrap().date = None;

    let error = facturx().prepare(&note).unwrap_err();
    assert_eq!(codes(&error), ["FR-CREDIT-NOTE"]);
}

#[test]
fn quantities_and_prices_keep_the_decimals_of_the_french_flow() {
    let fine =
        draft("F-2026-00042").line(Line::new("Énergie", dec!(1.2345), dec!(0.123456), dec!(20)));
    facturx().prepare(&fine).unwrap();

    let error = facturx()
        .prepare(&draft("F-2026-00042").line(Line::new(
            "Énergie",
            dec!(1.23456),
            dec!(10),
            dec!(20),
        )))
        .unwrap_err();
    assert_eq!(codes(&error), ["FR-DECIMALS"]);
}

/// BR-FR-DEC-02 counts the decimals as written: `3.00000` has five, though it is 3. An issued
/// invoice writes it `3`; a received one is held to what it wrote.
#[test]
fn decimals_are_counted_as_written() {
    let xml = facturx()
        .prepare(&draft("F-2026-00042").line(Line::new(
            "Énergie",
            dec!(3.00000),
            dec!(10),
            dec!(20),
        )))
        .unwrap()
        .xml();
    let written = "<ram:BilledQuantity unitCode=\"C62\">3<";
    assert!(
        xml.contains(written),
        "the quantity is written normalized:\n{xml}"
    );
    assert!(!french_codes(&xml).contains(&"FR-DECIMALS"));

    let received = xml.replacen(written, "<ram:BilledQuantity unitCode=\"C62\">3.00000<", 1);
    assert!(french_codes(&received).contains(&"FR-DECIMALS"));
}

#[test]
fn an_invoice_dated_outside_2000_to_2099_is_refused() {
    let invoice = Invoice::new("F-2100-00001", date("2100-01-04"), common::customer())
        .nature(Nature::Services)
        .line(Line::new("Conseil", dec!(1), dec!(100), dec!(20)));

    let error = facturx().prepare(&invoice).unwrap_err();
    assert_eq!(codes(&error), ["FR-DATE", "FR-DATE", "FR-DATE"], "{error}");
}

#[test]
fn a_due_date_or_a_delivery_date_outside_2000_to_2099_is_refused() {
    // Issued on 2099-12-15, it falls due 30 days later, in 2100.
    let late = Invoice::new("F-2099-0070", date("2099-12-15"), common::customer())
        .nature(Nature::Services)
        .line(Line::new("Conseil", dec!(1), dec!(100), dec!(20)));
    let early = single_line("F-2026-0071", dec!(100)).delivered_on(date("1999-12-31"));

    for invoice in [late, early] {
        let error = facturx().prepare(&invoice).unwrap_err();
        assert_eq!(codes(&error), ["FR-DATE"], "{error}");
    }
}

#[test]
fn a_business_in_an_overseas_department_is_in_the_french_b2b_flow() {
    let mut customer = common::customer();
    customer.address.country = "RE".to_owned();
    customer.address.post_code = "97400".to_owned();
    customer.address.city = "Saint-Denis".to_owned();
    let invoice = draft("F-2026-00042").line(Line::new("Conseil", dec!(1), dec!(100), dec!(8.5)));
    let invoice = Invoice {
        customer,
        ..invoice
    };

    let prepared = facturx().prepare(&invoice).unwrap();
    let xml = prepared.xml();
    assert!(xml.contains(">B2B<"), "treatment B2B");
    assert!(
        xml.contains(r#"schemeID="0225">222222226<"#),
        "directory address from the SIREN"
    );
}

#[test]
fn a_business_in_french_guiana_or_mayotte_is_e_reported_not_e_invoiced() {
    // VAT does not apply there (CGI, art. 294-1): the sale is e-reported, outside the B2B flow.
    for (country, post_code, city) in [("GF", "97300", "Cayenne"), ("YT", "97600", "Mamoudzou")] {
        let mut customer = common::customer().email("compta@globex.example");
        customer.vat_number = None;
        customer.address =
            Address::new("1 place des Palmistes", post_code, city).in_country(country);
        let invoice = Invoice {
            customer,
            ..draft("F-2026-00043").line(Line::new("Matériel", dec!(1), dec!(100), dec!(0)))
        }
        .nature(Nature::Goods)
        .exemption(Exemption::export());

        let prepared = facturx().prepare(&invoice).unwrap();
        let xml = prepared.xml();
        assert!(xml.contains(">B2BINT<"), "{country}: treatment B2BINT");
        assert!(
            !xml.contains(r#"schemeID="0225">222222226<"#),
            "{country}: no directory address"
        );
        assert!(
            xml.contains(r#"schemeID="0002">222222226<"#),
            "{country}: the SIREN is still stated"
        );
    }
}

#[test]
fn a_received_invoice_with_a_bad_siren_is_flagged() {
    let xml = facturx().xml(&invoice()).unwrap().replace(
        CUSTOMER_SIREN_ID,
        r#"<ram:ID schemeID="0002">443061842</ram:ID>"#,
    );

    // The buyer's VAT number and electronic address still carry the old SIREN: flagged as well.
    let codes = french_codes(&xml);
    for code in ["FR-BUYER-SIREN", "FR-BUYER-VAT", "FR-BUYER-ADDRESS"] {
        assert!(codes.contains(&code), "{code} in {codes:?}");
    }
    assert_eq!(codes.len(), 3, "{codes:?}");
    assert!(!FacturX::inspect(xml.as_bytes()).is_acceptable());
}

#[test]
fn a_received_invoice_with_the_vat_number_of_another_company_is_flagged() {
    let xml = facturx()
        .xml(&invoice())
        .unwrap()
        .replace("FR46222222226", "FR44111111118");

    assert_eq!(french_codes(&xml), ["FR-BUYER-VAT"]);
}

#[test]
fn what_cannot_be_read_is_not_acceptable_and_does_not_panic() {
    for bytes in [&b""[..], b"garbage", b"%PDF-1.7\n%%EOF", b"<xml"] {
        let inspection = FacturX::inspect(bytes);

        assert!(!inspection.is_acceptable(), "{bytes:?}");
        assert!(inspection.invoice().is_none(), "{bytes:?}");
        assert!(inspection.into_result().is_err(), "{bytes:?}");
    }
}

#[test]
fn a_failing_inspection_prints_the_report_and_the_french_findings() {
    let xml = facturx().xml(&invoice()).unwrap().replace(
        CUSTOMER_SIREN_ID,
        r#"<ram:ID schemeID="0002">443061842</ram:ID>"#,
    );

    let printed = FacturX::inspect(xml.as_bytes()).to_string();

    // EN 16931 accepts it: the first line says that the French rules refuse it all the same.
    assert!(
        printed
            .starts_with("Conclusion : facture à refuser : 3 anomalies aux règles françaises.\n"),
        "{printed}"
    );
    assert!(printed.contains("Règles françaises :"), "{printed}");
    assert!(printed.contains("[FR-BUYER-SIREN]"), "{printed}");

    let clean = FacturX::inspect(facturx().xml(&invoice()).unwrap().as_bytes()).to_string();
    // Acceptable as far as FacturX::inspect checks: it says the official rules did not run.
    assert!(
        clean.starts_with(
            "Conclusion : facture acceptable selon EN 16931 et les règles françaises du paquet ; \
             le schematron officiel du flux français n'a pas été exécuté (OfficialRules::inspect).\n"
        ),
        "{clean}"
    );
    assert!(clean.contains("aucune anomalie"), "{clean}");
}

#[test]
fn an_unreadable_document_is_concluded_refused() {
    let printed = FacturX::inspect(b"not an invoice").to_string();

    assert!(
        printed.starts_with("Conclusion : facture à refuser : EN 16931 la rejette.\n"),
        "{printed}"
    );
}

#[test]
fn a_line_discount_lowers_the_line_and_its_vat() {
    let discounted = draft("F-2026-0051")
        .line(
            Line::new("Accompagnement stratégique", dec!(3), dec!(450), dec!(20))
                .discount(Discount::percent(dec!(10)).reason("Remise fidélité")),
        )
        .line(Line::new(
            "Livre blanc imprimé",
            dec!(10),
            dec!(12.5),
            dec!(5.5),
        ));

    let prepared = facturx().prepare(&discounted).unwrap();
    let totals = &prepared.invoice().totals;

    // 1 350 − 135 = 1 215 at 20 %, and 125 at 5.5 %.
    assert_eq!(totals.line_total.to_string(), "1340.00");
    assert_eq!(totals.vat_total.unwrap().to_string(), "249.88");
    assert_eq!(totals.gross_total.to_string(), "1589.88");
    assert_eq!(prepared.view().lines[0].total, "1\u{a0}215,00\u{a0}€");
    assert_eq!(
        prepared.view().lines[0].discount,
        "Remise fidélité 10\u{a0}% : −135,00\u{a0}€"
    );
    assert_reads_back_valid(&prepared);
}

#[test]
fn a_percentage_off_the_whole_invoice_is_split_per_vat_rate() {
    let prepared = facturx()
        .prepare(&invoice().discount(Discount::percent(dec!(5))))
        .unwrap();
    let model = prepared.invoice();

    // 5 % of 1 350 at 20 % and of 125 at 5.5 %.
    assert_eq!(model.allowances.len(), 2);
    assert_eq!(model.allowances[0].amount.to_string(), "67.50");
    assert_eq!(model.allowances[1].amount.to_string(), "6.25");
    assert_eq!(model.totals.taxable_total.to_string(), "1401.25");
    // 1 282.50 × 20 % + 118.75 × 5.5 %.
    assert_eq!(model.totals.vat_total.unwrap().to_string(), "263.03");
    assert_eq!(model.totals.gross_total.to_string(), "1664.28");
    assert_eq!(prepared.view().totals.discounts.len(), 2);
    assert_reads_back_valid(&prepared);
}

#[test]
fn a_fixed_amount_off_needs_a_single_vat_rate() {
    let message = input_error(&invoice().discount(Discount::amount(dec!(100))));
    assert!(message.contains("plusieurs taux de TVA"), "{message}");

    let single = single_line("F-2026-0052", dec!(1000))
        .discount(Discount::amount(dec!(100)).reason("Geste commercial"));
    let prepared = facturx().prepare(&single).unwrap();
    assert_eq!(prepared.invoice().totals.gross_total.to_string(), "1080.00");
    assert_reads_back_valid(&prepared);
}

#[test]
fn a_discount_larger_than_its_line_is_refused() {
    let too_much = draft("F-2026-0053").line(
        Line::new("Conseil", dec!(1), dec!(100), dec!(20)).discount(Discount::amount(dec!(150))),
    );

    let message = input_error(&too_much);

    assert!(message.contains("ligne 1"), "{message}");
    assert!(message.contains("dépasse le montant"), "{message}");
}

#[test]
fn a_deposit_invoice_then_a_final_invoice_that_deducts_it() {
    let issued = facturx().prepare(&deposit()).unwrap();
    assert_eq!(issued.invoice().type_code.as_ref().unwrap().as_str(), "386");
    assert_eq!(issued.view().title, "Facture d'acompte");
    assert_reads_back_valid(&issued);

    let last = invoice().deducts_deposit("FA-2026-00001", date("2026-11-15"), dec!(500), dec!(20));
    let prepared = facturx().prepare(&last).unwrap();
    let model = prepared.invoice();

    // The deposit is a line of −500 at 20 %: the 20 % base is 1 350 − 500 = 850, and the VAT is
    // what is still owed, 170 + 6.88 on the 125 at 5.5 %. Nothing is deducted after the total.
    let taken_back = model.lines.last().unwrap();
    assert_eq!(taken_back.quantity.to_string(), "-1");
    assert_eq!(taken_back.net_amount.to_string(), "-500.00");
    assert_eq!(base_at(model, dec!(20)), "850.00");
    assert_eq!(model.totals.vat_total.unwrap().to_string(), "176.88");
    assert_eq!(model.totals.paid, None);
    assert_eq!(model.totals.due.to_string(), "1151.88");
    assert_eq!(model.business_process.as_deref(), Some("S4"));
    assert_eq!(model.preceding_invoices.len(), 1);
    assert_eq!(
        prepared.view().lines.last().unwrap().description,
        "Reprise de l'acompte FA-2026-00001 du 15/11/2026"
    );
    assert!(prepared.view().totals.deductions.is_empty());
    assert_reads_back_valid(&prepared);
}

#[test]
fn a_deposit_at_two_rates_comes_back_line_by_line_and_is_named_once() {
    let last = invoice()
        .deducts_deposit("FA-2026-00001", date("2026-11-15"), dec!(400), dec!(20))
        .deducts_deposit("FA-2026-00001", date("2026-11-15"), dec!(50), dec!(5.5));

    let prepared = facturx().prepare(&last).unwrap();
    let model = prepared.invoice();

    assert_eq!(model.lines.len(), 4);
    assert_eq!(base_at(model, dec!(20)), "950.00");
    assert_eq!(base_at(model, dec!(5.5)), "75.00");
    assert_eq!(model.preceding_invoices.len(), 1);
    assert_reads_back_valid(&prepared);
}

/// The taxable amount of the VAT breakdown row at `rate`.
fn base_at(model: &facturx_laravel_rust::en16931::Invoice, rate: rust_decimal::Decimal) -> String {
    model
        .vat_breakdown
        .iter()
        .find(|row| {
            row.rate
                .map(facturx_laravel_rust::en16931::Percentage::into_decimal)
                == Some(rate)
        })
        .unwrap()
        .taxable_amount
        .to_string()
}

#[test]
fn a_document_discount_does_not_apply_to_the_deposit_taken_back() {
    let last = single_line("F-2026-0067", dec!(1000))
        .discount(Discount::percent(dec!(10)))
        .deducts_deposit("FA-2026-00001", date("2026-11-15"), dec!(300), dec!(20));

    let prepared = facturx().prepare(&last).unwrap();
    let model = prepared.invoice();

    // 10 % of the 1 000 sold, then the 300 of the deposit: 600 before VAT.
    assert_eq!(model.allowances[0].amount.to_string(), "100.00");
    assert_eq!(model.totals.taxable_total.to_string(), "600.00");
}

#[test]
fn discounts_read_from_json() {
    let invoice: Invoice = serde_json::from_str(
        r#"{
            "number": "F-2026-0054",
            "issue_date": "2026-12-02",
            "nature": "services",
            "customer": {
                "name": "Globex SAS", "business": true, "siren": "222222226",
                "address": { "street": "5 avenue des Tilleuls", "post_code": "75011", "city": "Paris" }
            },
            "lines": [{
                "description": "Conseil", "quantity": 2, "unit_price": "500", "vat_rate": 20,
                "discount": { "percent": "10" }
            }],
            "discounts": [{ "amount": 50, "reason": "Geste commercial" }]
        }"#,
    )
    .unwrap();

    let prepared = facturx().prepare(&invoice).unwrap();

    // 1 000 − 100 − 50 = 850, + 20 %.
    assert_eq!(prepared.invoice().totals.gross_total.to_string(), "1020.00");
}

#[test]
fn successive_discounts_apply_each_on_what_the_previous_left() {
    let invoice = single_line("F-2026-0060", dec!(1000))
        .discount(Discount::percent(dec!(60)).reason("Remise de lancement"))
        .discount(Discount::percent(dec!(60)).reason("Remise fidélité"));

    let prepared = facturx().prepare(&invoice).unwrap();
    let model = prepared.invoice();

    // 60 % of 1 000, then 60 % of the 400 left.
    assert_eq!(model.allowances[0].amount.to_string(), "600.00");
    assert_eq!(model.allowances[1].amount.to_string(), "240.00");
    assert_eq!(
        model.allowances[1].base_amount.unwrap().to_string(),
        "400.00"
    );
    assert_eq!(model.totals.taxable_total.to_string(), "160.00");
    assert_reads_back_valid(&prepared);
}

#[test]
fn fixed_discounts_cannot_take_off_more_than_what_is_left() {
    let invoice = single_line("F-2026-0061", dec!(1000))
        .discount(Discount::amount(dec!(600)))
        .discount(Discount::amount(dec!(600)).reason("Geste commercial"));

    let message = input_error(&invoice);

    assert!(message.contains("« Geste commercial »"), "{message}");
    assert!(message.contains("dépasse le montant"), "{message}");
}

#[test]
fn a_discount_needs_a_percentage_or_an_amount_and_not_both() {
    let neither = Discount {
        percent: None,
        amount: None,
        reason: "Remise".to_owned(),
    };

    let message = input_error(&single_line("F-2026-0062", dec!(100)).discount(neither));

    assert!(
        message.contains("un pourcentage ou un montant"),
        "{message}"
    );
}

#[test]
fn a_negative_amount_paid_is_refused() {
    let message = input_error(&single_line("F-2026-0063", dec!(100)).paid(dec!(-10)));

    assert!(message.contains("montant déjà payé"), "{message}");
    assert!(message.contains("supérieur à zéro"), "{message}");
}

#[test]
fn a_deposit_of_zero_or_less_is_refused() {
    let invoice = single_line("F-2026-0064", dec!(100)).deducts_deposit(
        "FA-2026-00001",
        date("2026-11-15"),
        dec!(-5),
        dec!(20),
    );

    let message = input_error(&invoice);

    assert!(message.starts_with("[FX-DEPOSIT-AMOUNT]"), "{message}");
    assert!(message.contains("acompte « FA-2026-00001 »"), "{message}");
}

#[test]
fn deposits_cannot_exceed_what_is_invoiced_at_their_rate() {
    let too_much = single_line("F-2026-0065", dec!(1000)).deducts_deposit(
        "FA-2026-00001",
        date("2026-11-15"),
        dec!(5000),
        dec!(20),
    );
    let other_rate = single_line("F-2026-0068", dec!(1000)).deducts_deposit(
        "FA-2026-00001",
        date("2026-11-15"),
        dec!(100),
        dec!(10),
    );

    for (invoice, rate) in [(too_much, "20 %"), (other_rate, "10 %")] {
        let message = input_error(&invoice);
        assert!(message.starts_with("[FX-DEPOSIT-EXCEEDS]"), "{message}");
        assert!(message.contains(rate), "{message}");
    }
}

#[test]
fn what_was_paid_cannot_exceed_the_total() {
    let message = input_error(&single_line("F-2026-0069", dec!(1000)).paid(dec!(5000)));

    assert!(message.starts_with("[FX-PAID-EXCEEDS]"), "{message}");
    assert!(message.contains("5000"), "{message}");
    assert!(message.contains("1200.00"), "{message}");
}

#[test]
fn a_due_date_before_the_invoice_is_refused() {
    let message = input_error(&single_line("F-2026-0066", dec!(100)).due(date("2026-12-01")));

    assert!(message.contains("échéance"), "{message}");
    assert!(message.contains("01/12/2026"), "{message}");
}

#[test]
fn a_vat_rate_outside_zero_to_a_hundred_is_refused() {
    for rate in [dec!(-1), dec!(100.5), dec!(2000)] {
        let invoice = draft("F-2026-0067").line(Line::new("Conseil", dec!(1), dec!(100), rate));

        let message = input_error(&invoice);

        assert!(message.contains("ligne 1"), "{message}");
        assert!(message.contains("entre 0 et 100"), "{message}");
    }
}

#[test]
fn an_exemption_category_is_checked_and_read_in_any_case() {
    let unknown = zero_rated("F-2026-0068", Exemption::new("S", "Exonération"));
    let message = input_error(&unknown);
    assert!(
        message.contains("catégorie d'exonération « S »"),
        "{message}"
    );
    assert!(message.contains("E, AE, K, G, O"), "{message}");

    let lower = zero_rated(
        "F-2026-0069",
        Exemption::new(" ae ", "Autoliquidation").code("VATEX-FR-AE"),
    );
    let prepared = facturx().prepare(&lower).unwrap();
    assert_eq!(prepared.invoice().vat_breakdown[0].category.as_str(), "AE");
}

#[test]
fn a_line_outside_the_scope_of_vat_states_no_rate() {
    let mut out_of_scope = zero_rated(
        "F-2026-0070",
        Exemption::new("O", "Opération hors du champ de la TVA").code("VATEX-EU-O"),
    );
    out_of_scope.customer.vat_number = None;
    let no_vat = Seller {
        vat_number: None,
        ..seller()
    };

    let prepared = FacturX::new(no_vat, settings())
        .prepare(&out_of_scope)
        .unwrap();

    assert_eq!(prepared.invoice().lines[0].vat.rate, None);
    assert_reads_back_valid(&prepared);
}

#[test]
fn a_seller_iban_that_cannot_be_right_is_refused() {
    let wrong = Seller {
        iban: Some("FR7630006000011234567890188".to_owned()),
        ..seller()
    };

    let message = match FacturX::new(wrong, settings())
        .prepare(&invoice())
        .unwrap_err()
    {
        Error::Input(message) => message,
        other => panic!("expected an input error, got {other}"),
    };

    assert!(message.contains("FACTURX_IBAN"), "{message}");
    assert!(message.contains("n'est pas un IBAN valide"), "{message}");
}

#[test]
fn an_invoice_without_lines_is_refused() {
    let message = input_error(&draft("F-2026-0045"));

    assert!(message.contains("au moins une ligne"), "{message}");
}

#[test]
fn embedding_into_something_that_is_not_a_pdf_is_refused() {
    let error = facturx().embed(b"not a pdf", &invoice()).unwrap_err();

    assert!(matches!(error, Error::Embed(_)), "{error}");
}

/// The keys of a JSON object, sorted.
fn keys(value: &serde_json::Value) -> Vec<&str> {
    let mut keys: Vec<_> = value
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}

#[test]
fn every_document_states_the_date_of_the_sale_or_service() {
    // No date given: the invoice date, labelled by the nature of the operations.
    let plain = facturx().prepare(&invoice()).unwrap();
    assert_eq!(
        plain.invoice().delivery.as_ref().unwrap().date,
        Some(date("2026-12-02"))
    );
    assert_eq!(plain.view().delivery_label, "Prestation");
    assert!(!plain.xml().contains("<ram:ApplicableHeaderTradeDelivery/>"));

    let delivered = invoice()
        .nature(facturx_laravel_rust::Nature::Goods)
        .delivered_on(date("2026-11-28"));
    let prepared = facturx().prepare(&delivered).unwrap();
    assert_eq!(prepared.view().delivery_date, "28/11/2026");
    assert_eq!(prepared.view().delivery_label, "Livraison");

    // A credit note takes the date of the invoice it corrects.
    let note = facturx().prepare(&credit_note()).unwrap();
    assert_eq!(note.view().delivery_date, "02/12/2026");
}

#[test]
fn the_view_keeps_the_keys_that_published_templates_read() {
    let discounted = invoice()
        .discount(Discount::percent(dec!(5)))
        .paid(dec!(100));
    let prepared = facturx().prepare(&discounted).unwrap();
    let view = serde_json::to_value(prepared.view()).unwrap();

    assert_eq!(
        keys(&view),
        [
            "contract",
            "corrects",
            "customer",
            "date",
            "delivery",
            "delivery_date",
            "delivery_label",
            "due_date",
            "lines",
            "mentions",
            "notes",
            "number",
            "paid_in_full",
            "payment",
            "period",
            "purchase_order",
            "seller",
            "title",
            "totals",
            "vat",
        ]
    );
    assert_eq!(
        keys(&view["seller"]),
        ["address", "contact", "ids", "legal", "name"]
    );
    assert_eq!(keys(&view["customer"]), keys(&view["seller"]));
    assert_eq!(
        keys(&view["lines"][0]),
        [
            "description",
            "discount",
            "quantity",
            "total",
            "unit_price",
            "vat_rate"
        ]
    );
    assert_eq!(keys(&view["vat"][0]), ["amount", "base", "rate"]);
    assert_eq!(
        keys(&view["totals"]),
        [
            "deductions",
            "discounts",
            "due",
            "due_label",
            "gross",
            "lines",
            "net",
            "paid",
            "vat",
            "vat_in_euros"
        ]
    );
    assert_eq!(keys(&view["totals"]["discounts"][0]), ["amount", "label"]);
}

#[test]
fn the_bundled_template_reads_only_keys_the_view_carries() {
    let template = include_str!("../templates/invoice.typ");
    let prepared = facturx().prepare(&invoice()).unwrap();
    let view = serde_json::to_value(prepared.view()).unwrap();

    let mut read = 0;
    for (index, _) in template.match_indices("f.") {
        if template[..index].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.') {
            continue;
        }
        let key: String = template[index + 2..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        assert!(view.get(&key).is_some(), "the template reads f.{key}");
        read += 1;
    }
    assert!(read > 10, "the scan found only {read} reads");
}

#[cfg(feature = "database")]
mod fake_numbering {
    use super::{FacturX, date};
    use facturx_laravel_rust::Kind;

    #[laravel::test]
    async fn a_fake_counts_numbers_in_memory_without_a_database() {
        let facturx = FacturX::fake();
        let day = date("2026-12-02");

        assert_eq!(
            facturx.next_number(Kind::Invoice, day).await.unwrap(),
            "F-2026-00001"
        );
        assert_eq!(
            facturx.next_number(Kind::Invoice, day).await.unwrap(),
            "F-2026-00002"
        );
    }

    #[laravel::test]
    async fn a_fake_keeps_one_series_per_kind_and_per_year() {
        let facturx = FacturX::fake();
        facturx
            .next_number(Kind::Invoice, date("2026-12-02"))
            .await
            .unwrap();

        assert_eq!(
            facturx
                .next_number(Kind::CreditNote, date("2026-12-02"))
                .await
                .unwrap(),
            "A-2026-00001"
        );
        assert_eq!(
            facturx
                .next_number(Kind::Invoice, date("2027-01-03"))
                .await
                .unwrap(),
            "F-2027-00001"
        );
    }
}
