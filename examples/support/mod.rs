//! Shared by the examples. In an application the seller comes from `.env` (`FACTURX_SELLER_*`).
#![allow(dead_code, reason = "each example uses a subset")]

use facturx_laravel_rust::{
    Address, Customer, Date, Discount, FacturX, Invoice, Line, Nature, Seller, Settings,
    identifiers,
};
use rust_decimal::dec;

/// A service for a seller built in code, with the default settings.
pub fn facturx() -> FacturX {
    FacturX::new(seller(), Settings::default())
}

pub fn seller() -> Seller {
    Seller {
        name: "Atelier Exemple SAS".to_owned(),
        siren: "111111118".to_owned(),
        siret: Some("11111111800019".to_owned()),
        vat_number: identifiers::vat_number("111111118"),
        legal_form: Some("SAS au capital de 10 000 €".to_owned()),
        address: Address::new("12 rue des Lilas", "69003", "Lyon"),
        email: Some("factures@atelier-exemple.fr".to_owned()),
        iban: Some("FR7630006000011234567890189".to_owned()),
        bic: Some("AGRIFRPPXXX".to_owned()),
        ..Seller::default()
    }
}

/// A French business customer: its SIREN is mandatory.
pub fn globex() -> Customer {
    Customer::business(
        "Globex SAS",
        "222222226",
        Address::new("5 avenue des Tilleuls", "75011", "Paris"),
    )
    .vat_number("FR46222222226")
}

pub fn today() -> Date {
    Date::new(2026, 12, 2).expect("a valid date")
}

/// Every feature the template prints: discounts, a deposit, a delivery address, a note.
pub fn fully_loaded() -> Invoice {
    let mut loaded = Invoice::new("F-2026-00042", today(), globex())
        .nature(Nature::Mixed)
        .line(Line::new("Accompagnement stratégique", dec!(3), dec!(450), dec!(20)).unit("DAY"))
        .line(Line::new(
            "Livre blanc imprimé",
            dec!(10),
            dec!(12.5),
            dec!(5.5),
        ))
        .discount(Discount::percent(dec!(5)).reason("Remise partenaire"))
        .deducts_deposit(
            "FA-2026-00001",
            Date::new(2026, 11, 15).expect("a valid date"),
            dec!(500),
            dec!(20),
        )
        .purchase_order("BC-7781")
        .delivered_to(Address::new("ZA des Plaines", "38000", "Grenoble"))
        .note("Merci pour votre confiance.");
    loaded.lines[0].discount = Some(Discount::percent(dec!(10)).reason("Remise fidélité"));
    loaded
}
