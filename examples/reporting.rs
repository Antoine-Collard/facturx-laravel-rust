//! E-reporting and life-cycle statuses: what a seller reports about its B2C and international
//! sales and their payments (flux 10), and what seller and buyer say about an invoice once sent
//! (CDAR). Writes each file into `target/reports`, for the official rules (`fr-ctc-flux10`,
//! `fr-ctc-cdar`) and the `DGFiP`'s XSD.
//!
//! `cargo run --example reporting`

mod support;

use std::fs;
use std::path::Path;

use facturx_laravel_rust::ereporting::{
    Category, Declarant, PaymentsReport, Sender, TransactionsReport,
};
use facturx_laravel_rust::status::Status;
use facturx_laravel_rust::{Address, Customer, Date, Exemption, Invoice, Line, Nature, en16931};
use rust_decimal::dec;

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::new(year, month, day).expect("a valid date")
}

fn prepared(invoice: &Invoice) -> Result<en16931::Invoice, facturx_laravel_rust::Error> {
    Ok(support::facturx().prepare(invoice)?.invoice().clone())
}

/// What the seller sold in the period.
struct Sales {
    /// To a private person, goods and services.
    sale: Invoice,
    /// To a private person, a credit note.
    refund: Invoice,
    /// To a business in Germany.
    germany: Invoice,
    /// To a French business: e-invoiced, then collected or refused.
    globex: Invoice,
}

fn sales() -> Sales {
    let person = Customer::person(
        "Jeanne Martin",
        Address::new("3 place aux Herbes", "69003", "Lyon"),
    )
    .email("jeanne.martin@example.com");

    // A day of sales to private persons: a mixed sale, and a credit note.
    let sale = Invoice::new("F-2026-00101", date(2026, 12, 2), person.clone())
        .nature(Nature::Mixed)
        .line(Line::new(
            "Atelier de formation",
            dec!(1),
            dec!(600),
            dec!(20),
        ))
        .line(Line::new("Manuel imprimé", dec!(2), dec!(25), dec!(5.5)));
    let refund = Invoice::credit_note(
        "A-2026-00007",
        date(2026, 12, 4),
        person,
        "F-2026-00090",
        date(2026, 11, 20),
    )
    .nature(Nature::Services)
    .line(Line::new("Séance annulée", dec!(1), dec!(80), dec!(20)));
    // Services to a business established in Germany, VAT self-assessed by the buyer.
    let germany = Invoice::new(
        "F-2026-00102",
        date(2026, 12, 3),
        Customer::foreign_business(
            "Beispiel GmbH",
            Address::new("Friedrichstraße 10", "10117", "Berlin").in_country("DE"),
        )
        .vat_number("DE123456789")
        .email("rechnungen@beispiel.example"),
    )
    .nature(Nature::Services)
    .line(Line::new("Audit", dec!(2), dec!(800), dec!(0)))
    .exemption(Exemption::eu_reverse_charge());
    // Services to a French business: e-invoiced, then collected or refused.
    let globex = Invoice::new("F-2026-00103", date(2026, 12, 2), support::globex())
        .nature(Nature::Services)
        .line(Line::new("Conseil", dec!(3), dec!(450), dec!(20)))
        .line(Line::new("Livre blanc", dec!(10), dec!(12.5), dec!(5.5)));
    Sales {
        sale,
        refund,
        germany,
        globex,
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let declarant = || Declarant::seller("111111118", "Atelier Exemple SAS");
    let platform = || Sender::new("0042", "Plateforme Exemple");
    let Sales {
        sale,
        refund,
        germany,
        globex,
    } = sales();

    let mut transactions = TransactionsReport::new(
        declarant(),
        platform(),
        date(2026, 12, 1),
        date(2026, 12, 10),
    )
    .created_at(date(2026, 12, 11), 9 * 3600);
    transactions
        .mixed_sale(&prepared(&sale)?, |line| {
            if line.item.name.as_deref() == Some("Manuel imprimé") {
                Nature::Goods
            } else {
                Nature::Services
            }
        })?
        .invoice(&prepared(&refund)?)?
        .invoice(&prepared(&germany)?)?
        .day_total(
            date(2026, 12, 5),
            "EUR",
            Category::Margin,
            dec!(20),
            dec!(150),
            dec!(30),
        )?
        // The 3 sales of that day's till ticket.
        .day_count(date(2026, 12, 5), "EUR", Category::Margin, 3)?;

    let mut corrective = TransactionsReport::new(
        declarant(),
        platform(),
        date(2026, 12, 1),
        date(2026, 12, 10),
    )
    .corrective()
    .created_at(date(2026, 12, 14), 8 * 3600);
    corrective
        .mixed_sale(&prepared(&sale)?, |_| Nature::Services)?
        .invoice(&prepared(&germany)?)?;

    let mut payments = PaymentsReport::new(
        declarant(),
        platform(),
        date(2026, 12, 1),
        date(2026, 12, 31),
    )
    .created_at(date(2027, 1, 5), 9 * 3600);
    payments
        .sale_paid(&prepared(&sale)?, date(2026, 12, 2))?
        .day_payments(
            date(2026, 12, 9),
            &[(dec!(20), dec!(96)), (dec!(5.5), dec!(10.55))],
        )?
        .invoice_payment(
            "F-2026-00099",
            date(2026, 11, 28),
            date(2026, 12, 15),
            &[(dec!(20), dec!(1200))],
        )?;

    let mut files = vec![
        ("transactions.xml", transactions.xml()?),
        ("transactions-corrective.xml", corrective.xml()?),
        ("payments.xml", payments.xml()?),
    ];
    files.extend(statuses(&prepared(&globex)?)?);

    let dir = Path::new("target/reports");
    fs::create_dir_all(dir)?;
    for (name, xml) in files {
        fs::write(dir.join(name), xml)?;
        println!("{}", dir.join(name).display());
    }
    Ok(())
}

/// What seller and buyer say about an invoice once sent: collected, refused, approved…
fn statuses(
    invoiced: &en16931::Invoice,
) -> Result<Vec<(&'static str, String)>, facturx_laravel_rust::Error> {
    let at = |day| (date(2026, 12, day), 10 * 3600);
    let status = |status: Status, (day, seconds): (Date, u32)| {
        status.platform("0042").created_at(day, seconds)
    };
    Ok(vec![
        (
            "status-212-collected.xml",
            status(Status::collected(invoiced, date(2026, 12, 20))?, at(20)).xml()?,
        ),
        (
            "status-212-partly-collected.xml",
            status(
                Status::collected_amounts(invoiced, date(2026, 12, 10), &[(dec!(20), dec!(800))])?,
                at(10),
            )
            .xml()?,
        ),
        (
            "status-210-refused.xml",
            status(
                Status::refused(
                    invoiced,
                    date(2026, 12, 4),
                    "TX_TVA_ERR",
                    "Le livre blanc est à 5,5 %, le conseil à 20 %.",
                ),
                at(4),
            )
            .received_on(date(2026, 12, 3))
            .xml()?,
        ),
        (
            "status-204-taken-over.xml",
            status(Status::taken_over(invoiced, date(2026, 12, 3)), at(3)).xml()?,
        ),
        (
            "status-205-approved.xml",
            status(Status::approved(invoiced, date(2026, 12, 5)), at(5)).xml()?,
        ),
        (
            "status-207-disputed.xml",
            status(
                Status::disputed(
                    invoiced,
                    date(2026, 12, 5),
                    "QTE_ERR",
                    "Deux jours de conseil, pas trois.",
                ),
                at(5),
            )
            .xml()?,
        ),
        (
            "status-208-suspended.xml",
            status(
                Status::suspended(
                    invoiced,
                    date(2026, 12, 5),
                    "JUSTIF_ABS",
                    "Joignez le bon de commande.",
                ),
                at(5),
            )
            .xml()?,
        ),
        (
            "status-211-payment-sent.xml",
            status(
                Status::payment_sent(invoiced, date(2026, 12, 18), &[(dec!(20), dec!(1620))]),
                at(18),
            )
            .xml()?,
        ),
    ])
}
