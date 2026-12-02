#![allow(dead_code, reason = "each test binary uses a subset of the builders")]

use facturx_laravel_rust::{
    Address, Customer, Date, Discount, Error, Exemption, FacturX, Invoice, Line, Nature, Prepared,
    Seller, Settings, identifiers,
};
use rust_decimal::dec;

pub const SELLER_SIREN: &str = "111111118";
pub const CUSTOMER_SIREN: &str = "222222226";

pub fn seller() -> Seller {
    Seller {
        name: "Atelier Exemple SAS".to_owned(),
        siren: SELLER_SIREN.to_owned(),
        siret: Some("11111111800019".to_owned()),
        vat_number: identifiers::vat_number(SELLER_SIREN),
        legal_form: Some("SAS au capital de 10 000 €".to_owned()),
        address: Address::new("12 rue des Lilas", "69003", "Lyon"),
        email: Some("factures@atelier-exemple.fr".to_owned()),
        iban: Some("FR7630006000011234567890189".to_owned()),
        bic: Some("AGRIFRPPXXX".to_owned()),
        ..Seller::default()
    }
}

pub fn settings() -> Settings {
    Settings::default()
}

pub fn facturx() -> FacturX {
    FacturX::new(seller(), settings())
}

pub fn date(text: &str) -> Date {
    Date::parse(text).unwrap()
}

/// A French business, with its VAT number.
pub fn customer() -> Customer {
    Customer::business(
        "Globex SAS",
        CUSTOMER_SIREN,
        Address::new("5 avenue des Tilleuls", "75011", "Paris"),
    )
    .vat_number(identifiers::vat_number(CUSTOMER_SIREN).unwrap())
}

/// A private person, who needs no SIREN, reached at her e-mail.
pub fn person() -> Customer {
    Customer::person(
        "Jeanne Martin",
        Address::new("3 place aux Herbes", "69003", "Lyon"),
    )
    .email("jeanne.martin@example.com")
}

/// An invoice of services to the business customer, issued on 2026-12-02, with no line yet.
pub fn draft(number: &str) -> Invoice {
    Invoice::new(number, date("2026-12-02"), customer()).nature(Nature::Services)
}

/// One line at 20 %.
pub fn single_line(number: &str, price: rust_decimal::Decimal) -> Invoice {
    draft(number).line(Line::new("Conseil", dec!(1), price, dec!(20)))
}

/// 3 × 450 at 20 % and 10 × 12.50 at 5.5 %.
pub fn invoice() -> Invoice {
    draft("F-2026-00042")
        .line(Line::new("Accompagnement stratégique", dec!(3), dec!(450), dec!(20)).unit("DAY"))
        .line(Line::new(
            "Livre blanc imprimé",
            dec!(10),
            dec!(12.5),
            dec!(5.5),
        ))
}

/// Every feature the template prints: discounts, a deposit, a delivery address, a note.
pub fn fully_loaded() -> Invoice {
    let mut loaded = invoice()
        .discount(Discount::percent(dec!(5)).reason("Remise partenaire"))
        .deducts_deposit("FA-2026-00001", date("2026-11-15"), dec!(500), dec!(20))
        .purchase_order("BC-7781")
        .delivered_to(Address::new("ZA des Plaines", "38000", "Grenoble"))
        .note("Merci pour votre confiance.");
    loaded.lines[0].discount = Some(Discount::percent(dec!(10)).reason("Remise fidélité"));
    loaded
}

/// Corrects `invoice()`.
pub fn credit_note() -> Invoice {
    Invoice::credit_note(
        "A-2026-00001",
        date("2026-12-10"),
        customer(),
        "F-2026-00042",
        date("2026-12-02"),
    )
    .nature(Nature::Services)
    .line(Line::new(
        "Remise commerciale",
        dec!(1),
        dec!(100),
        dec!(20),
    ))
}

pub fn deposit() -> Invoice {
    Invoice::deposit("FA-2026-00001", date("2026-11-15"), customer())
        .nature(Nature::Services)
        .line(Line::new(
            "Acompte de 30 % sur la mission",
            dec!(1),
            dec!(500),
            dec!(20),
        ))
}

pub fn reverse_charge(number: &str) -> Invoice {
    draft(number)
        .line(Line::new(
            "Travaux de gros œuvre",
            dec!(1),
            dec!(5000),
            dec!(0),
        ))
        .exemption(Exemption::reverse_charge())
}

/// The French rule codes of a refused invoice.
pub fn codes(error: &Error) -> Vec<&'static str> {
    match error {
        Error::French(issues) => issues.iter().map(|i| i.code).collect(),
        other => panic!("expected French issues, got {other}"),
    }
}

/// The invoice, written as XML and read back, is accepted by EN 16931 and the French rules.
pub fn assert_reads_back_valid(prepared: &Prepared) {
    let inspection = FacturX::inspect(prepared.xml().as_bytes());
    assert!(inspection.is_acceptable(), "{inspection}");
}
