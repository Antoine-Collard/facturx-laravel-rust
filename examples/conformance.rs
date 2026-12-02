//! Writes one Factur-X PDF per case into `target/conformance`, for an external validator such as
//! Mustang: B2B services and goods, credit note, deposit and final invoice, an invoice paid in full,
//! VAT franchise, reverse charge, intra-community supply, a private customer and a business in
//! Réunion.
//!
//! `cargo run --example conformance --all-features`

mod support;

use std::fs;
use std::path::Path;

use facturx_laravel_rust::{
    Address, Customer, Date, Discount, Exemption, FacturX, Invoice, Line, Nature, Settings,
};
use laravel::testing::prelude::*;
use rust_decimal::dec;

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::new(year, month, day).expect("a valid date")
}

fn germany() -> Address {
    Address::new("Friedrichstraße 10", "10117", "Berlin").in_country("DE")
}

type Case = (&'static str, FacturX, Invoice);

fn cases() -> Vec<Case> {
    let mut cases = business_cases();
    cases.extend(vat_regime_cases());
    cases
}

/// Ordinary B2B documents: services, goods, credit note, deposit and final invoice.
fn business_cases() -> Vec<Case> {
    let today = support::today();
    vec![
        (
            "b2b-services",
            support::facturx(),
            Invoice::new("F-2026-00101", today, support::globex())
                .line(
                    Line::new("Accompagnement stratégique", dec!(3), dec!(450), dec!(20))
                        .unit("DAY"),
                )
                .line(Line::new(
                    "Livre blanc imprimé",
                    dec!(10),
                    dec!(12.5),
                    dec!(5.5),
                ))
                .discount(Discount::percent(dec!(5)).reason("Remise partenaire")),
        ),
        (
            "b2b-goods-delivery",
            support::facturx(),
            Invoice::new("F-2026-00102", today, support::globex())
                .line(Line::new("Établi en chêne", dec!(2), dec!(890), dec!(20)))
                .nature(Nature::Goods)
                .delivered_to(Address::new("ZA des Plaines", "38000", "Grenoble"))
                .delivered_on(date(2026, 11, 28)),
        ),
        (
            "credit-note",
            support::facturx(),
            Invoice::credit_note(
                "A-2026-00001",
                today,
                support::globex(),
                "F-2026-00101",
                today,
            )
            .line(Line::new(
                "Remise commerciale",
                dec!(1),
                dec!(100),
                dec!(20),
            )),
        ),
        (
            "deposit",
            support::facturx(),
            Invoice::deposit("FA-2026-00001", date(2026, 11, 15), support::globex()).line(
                Line::new(
                    "Acompte de 30 % sur la mission",
                    dec!(1),
                    dec!(500),
                    dec!(20),
                ),
            ),
        ),
        (
            "final-after-deposit",
            support::facturx(),
            Invoice::new("F-2026-00103", today, support::globex())
                .line(Line::new(
                    "Mission de conseil",
                    dec!(1),
                    dec!(1500),
                    dec!(20),
                ))
                .deducts_deposit("FA-2026-00001", Some(date(2026, 11, 15)), dec!(600)),
        ),
        (
            "paid-in-full",
            support::facturx(),
            Invoice::new("F-2026-00108", today, support::globex())
                .line(Line::new(
                    "Formation d'une journée",
                    dec!(1),
                    dec!(100),
                    dec!(20),
                ))
                .paid(dec!(120)),
        ),
    ]
}

/// VAT franchise, reverse charge, intra-community supply, and a private customer.
fn vat_regime_cases() -> Vec<Case> {
    let today = support::today();
    let mut franchised = support::seller();
    franchised.vat_number = None;
    let franchise = FacturX::new(
        franchised,
        Settings {
            vat_franchise: true,
            ..Settings::default()
        },
    );
    let muster = Customer::foreign_business("Muster GmbH", germany()).vat_number("DE123456789");
    let reunion = Customer::business(
        "Comptoir Bourbon SARL",
        "222222226",
        Address::new("10 rue de Paris", "97400", "Saint-Denis").in_country("RE"),
    );

    vec![
        (
            "franchise-293B",
            franchise,
            Invoice::new("F-2026-00104", today, support::globex())
                .line(Line::new("Mission de conseil", dec!(4), dec!(400), dec!(0)).unit("DAY")),
        ),
        (
            "reverse-charge",
            support::facturx(),
            Invoice::new("F-2026-00105", today, support::globex())
                .line(Line::new(
                    "Travaux de gros œuvre",
                    dec!(1),
                    dec!(5000),
                    dec!(0),
                ))
                .exemption(Exemption::reverse_charge()),
        ),
        (
            "intra-community",
            support::facturx(),
            Invoice::new("F-2026-00106", today, muster)
                .line(Line::new(
                    "Livre blanc imprimé",
                    dec!(200),
                    dec!(12.5),
                    dec!(0),
                ))
                .nature(Nature::Goods)
                .exemption(Exemption::intra_community())
                .delivered_to(germany())
                .delivered_on(date(2026, 11, 28)),
        ),
        (
            "b2c-person",
            support::facturx(),
            Invoice::new(
                "F-2026-00107",
                today,
                Customer::person(
                    "Jeanne Martin",
                    Address::new("3 place aux Herbes", "69003", "Lyon"),
                ),
            )
            .line(Line::new("Atelier découverte", dec!(1), dec!(80), dec!(20))),
        ),
        (
            "b2b-reunion",
            support::facturx(),
            Invoice::new("F-2026-00109", today, reunion).line(Line::new(
                "Mission de conseil",
                dec!(2),
                dec!(450),
                dec!(8.5),
            )),
        ),
    ]
}

fn main() -> laravel::Result<()> {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/conformance");
    fs::create_dir_all(&out)?;
    // Rendering reads the clock of the application it runs in.
    let app = Application::configure()
        .for_testing(out.to_str().expect("a UTF-8 path"))
        .create();
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;

    runtime.block_on(app.scope(async || {
        for (name, facturx, invoice) in cases() {
            let pdf = facturx.pdf(&invoice).await?;
            let path = out.join(format!("{name}.pdf"));
            fs::write(&path, pdf.bytes())?;
            println!("{}", path.display());
        }
        Ok(())
    }))
}
