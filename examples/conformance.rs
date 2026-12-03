//! Writes one Factur-X PDF per case into `target/conformance`, for an external validator such as
//! Mustang: B2B services and goods, credit note, deposit, credit note on a deposit and final
//! invoice, an invoice paid in full, VAT on debits with an early-payment discount, VAT franchise,
//! reverse charge in France and in the EU, intra-community supply, a private customer, a
//! business in Réunion, and a month of subscription collected by direct debit or paid by card.
//! The XML of each case goes to `target/conformance/xml`.
//!
//! `cargo run --example conformance --all-features`

mod support;

use std::fs;
use std::path::Path;

use facturx_laravel_rust::{
    Address, Customer, Date, Discount, Exemption, FacturX, Invoice, Line, Nature, Payment, Seller,
    Settings,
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
    cases.extend(deposit_cases());
    cases.extend(vat_regime_cases());
    cases.extend(subscription_cases());
    cases.extend(marketplace_cases());
    cases.push((
        // In US dollars, its VAT also in euros at the ECB's rate (BR-FR-CO-12).
        "foreign-currency",
        support::facturx(),
        Invoice::new("F-2026-00701", support::today(), support::globex())
            .nature(Nature::Services)
            .line(Line::new("Audit", dec!(1), dec!(1000), dec!(20)))
            .currency("USD")
            .exchange_rate(dec!(1.0823)),
    ));
    cases
}

/// Sold on a marketplace that collected the payment, issued by a third party under a billing
/// mandate, and self-billed by the customer for its supplier.
fn marketplace_cases() -> Vec<Case> {
    let today = support::today();
    let service = |number: &str| {
        Invoice::new(number, today, support::globex())
            .nature(Nature::Services)
            .line(Line::new(
                "Prestation de conseil",
                dec!(1),
                dec!(1000),
                dec!(20),
            ))
    };
    vec![
        (
            "marketplace-paid",
            support::facturx(),
            service("F-2026-00601")
                .paid(dec!(1200))
                .due(today)
                .payment(Payment::intermediary(
                    "Place Exemple SAS",
                    Some("333333334"),
                )),
        ),
        (
            "billing-mandate",
            support::facturx(),
            service("MP-2026-00001").issued_by("Place Exemple SAS"),
        ),
        (
            "self-billed",
            support::facturx(),
            service("AF-2026-00001").self_billed(),
        ),
        (
            "self-billed-credit-note",
            support::facturx(),
            Invoice::credit_note(
                "AA-2026-00001",
                today,
                support::globex(),
                "AF-2026-00001",
                today,
            )
            .nature(Nature::Services)
            .line(Line::new(
                "Remise sur prestation",
                dec!(1),
                dec!(100),
                dec!(20),
            ))
            .self_billed(),
        ),
    ]
}

/// A month of subscription under a contract: collected by SEPA direct debit, or paid by card.
fn subscription_cases() -> Vec<Case> {
    let today = support::today();
    let collector = FacturX::new(
        Seller {
            sepa_creditor_id: Some("FR72ZZZ123456".to_owned()),
            ..support::seller()
        },
        Settings::default(),
    );
    let month = |number: &str| {
        Invoice::new(number, today, support::globex())
            .nature(Nature::Services)
            .line(Line::new(
                "Abonnement Pro, décembre",
                dec!(1),
                dec!(49),
                dec!(20),
            ))
            .contract("ABO-0007")
            .period(date(2026, 12, 1), date(2026, 12, 31))
    };
    vec![
        (
            "subscription-direct-debit",
            collector,
            month("F-2026-00200").payment(Payment::direct_debit(
                "MANDAT-0007",
                "FR7630004000031234567890143",
            )),
        ),
        (
            "subscription-card-paid",
            support::facturx(),
            month("F-2026-00201")
                .paid(dec!(58.80))
                .due(today)
                .payment(Payment::card_ending("4242")),
        ),
    ]
}

/// Ordinary B2B documents: services and goods, goods, credit note, paid in full, VAT on debits.
fn business_cases() -> Vec<Case> {
    let today = support::today();
    vec![
        (
            // A service and books sold on their own: two independent operations, two VAT rates.
            "b2b-mixed",
            support::facturx(),
            Invoice::new("F-2026-00101", today, support::globex())
                .nature(Nature::Mixed)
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
            .nature(Nature::Services)
            .line(Line::new(
                "Remise commerciale",
                dec!(1),
                dec!(100),
                dec!(20),
            )),
        ),
        (
            "paid-in-full",
            support::facturx(),
            Invoice::new("F-2026-00108", today, support::globex())
                .nature(Nature::Services)
                .line(Line::new(
                    "Formation d'une journée",
                    dec!(1),
                    dec!(100),
                    dec!(20),
                ))
                .paid(dec!(120))
                .due(date(2026, 11, 30)),
        ),
        (
            "vat-on-debits",
            FacturX::new(
                support::seller(),
                Settings {
                    vat_on_debits: true,
                    ..Settings::default()
                },
            ),
            Invoice::new("F-2026-00110", today, support::globex())
                .nature(Nature::Services)
                .line(Line::new("Mission de conseil", dec!(1), dec!(900), dec!(20)))
                .early_payment_discount(
                    "2 % pour paiement sous 10 jours ; la taxe déductible est limitée au prix effectivement payé",
                ),
        ),
    ]
}

/// A deposit invoice, a credit note on it, and the final invoice that takes it back.
fn deposit_cases() -> Vec<Case> {
    let today = support::today();
    vec![
        (
            "deposit",
            support::facturx(),
            Invoice::deposit("FA-2026-00001", date(2026, 11, 15), support::globex())
                .nature(Nature::Services)
                .line(Line::new(
                    "Acompte de 30 % sur la mission",
                    dec!(1),
                    dec!(500),
                    dec!(20),
                )),
        ),
        (
            "deposit-credit-note",
            support::facturx(),
            Invoice::deposit_credit_note(
                "A-2026-00002",
                today,
                support::globex(),
                "FA-2026-00001",
                date(2026, 11, 15),
            )
            .nature(Nature::Services)
            .line(Line::new(
                "Annulation de l'acompte de 30 % sur la mission",
                dec!(1),
                dec!(500),
                dec!(20),
            )),
        ),
        (
            "final-after-deposit",
            support::facturx(),
            Invoice::new("F-2026-00103", today, support::globex())
                .nature(Nature::Services)
                .line(Line::new(
                    "Mission de conseil",
                    dec!(1),
                    dec!(1500),
                    dec!(20),
                ))
                .deducts_deposit("FA-2026-00001", date(2026, 11, 15), dec!(500), dec!(20)),
        ),
        (
            // Both deposit invoices in BG-3, as the Factur-X schema allows.
            "final-after-two-deposits",
            support::facturx(),
            Invoice::new("F-2026-00104", today, support::globex())
                .nature(Nature::Services)
                .line(Line::new(
                    "Mission de conseil",
                    dec!(1),
                    dec!(3000),
                    dec!(20),
                ))
                .deducts_deposit("FA-2026-00002", date(2026, 10, 15), dec!(500), dec!(20))
                .deducts_deposit("FA-2026-00003", date(2026, 11, 15), dec!(700), dec!(20)),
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
    let muster = Customer::foreign_business("Muster GmbH", germany())
        .vat_number("DE123456789")
        .email("rechnung@muster.example");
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
                .nature(Nature::Services)
                .line(Line::new("Mission de conseil", dec!(4), dec!(400), dec!(0)).unit("DAY")),
        ),
        (
            "reverse-charge",
            support::facturx(),
            Invoice::new("F-2026-00105", today, support::globex())
                .nature(Nature::Services)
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
            Invoice::new("F-2026-00106", today, muster.clone())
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
            "eu-reverse-charge",
            support::facturx(),
            Invoice::new("F-2026-00111", today, muster)
                .nature(Nature::Services)
                .line(Line::new("Audit de sécurité", dec!(2), dec!(900), dec!(0)).unit("DAY"))
                .exemption(Exemption::eu_reverse_charge()),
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
                )
                .email("jeanne.martin@example.com"),
            )
            .nature(Nature::Services)
            .line(Line::new("Atelier découverte", dec!(1), dec!(80), dec!(20))),
        ),
        (
            "b2b-reunion",
            support::facturx(),
            Invoice::new("F-2026-00109", today, reunion)
                .nature(Nature::Services)
                .line(Line::new(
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
    // The XML of each case too, as the PDF carries it, for validators that read XML only.
    let xml = out.join("xml");
    fs::create_dir_all(&xml)?;
    // Rendering reads the clock of the application it runs in.
    let app = Application::configure()
        .for_testing(out.to_str().expect("a UTF-8 path"))
        .create();
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;

    runtime.block_on(app.scope(async || {
        for (name, facturx, invoice) in cases() {
            fs::write(xml.join(format!("{name}.xml")), facturx.xml(&invoice)?)?;
            let pdf = facturx.pdf(&invoice).await?;
            let path = out.join(format!("{name}.pdf"));
            fs::write(&path, pdf.bytes())?;
            println!("{}", path.display());
        }
        Ok(())
    }))
}
