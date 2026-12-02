//! Discounts on a line, then on the whole invoice.
//!
//! `cargo run --example discounts`

mod support;

use facturx_laravel_rust::{Discount, Invoice, Line, Nature};
use rust_decimal::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let facturx = support::facturx();

    let invoice = Invoice::new("F-2026-00042", support::today(), support::globex())
        .nature(Nature::Mixed)
        .line(
            Line::new("Accompagnement stratégique", dec!(3), dec!(450), dec!(20))
                .discount(Discount::percent(dec!(10)).reason("Remise fidélité")),
        )
        .line(Line::new(
            "Livre blanc imprimé",
            dec!(10),
            dec!(12.50),
            dec!(5.5),
        ))
        // On the whole invoice, split per VAT rate. A fixed `Discount::amount` is refused
        // when the invoice has several VAT rates.
        .discount(Discount::percent(dec!(5)).reason("Remise partenaire"));

    let prepared = facturx.prepare(&invoice)?;
    println!("TTC {}", prepared.invoice().totals.gross_total);
    Ok(())
}
