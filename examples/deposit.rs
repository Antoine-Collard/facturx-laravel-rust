//! A deposit invoice (type 386), then the final invoice that deducts it.
//!
//! `cargo run --example deposit`

mod support;

use facturx_laravel_rust::{Date, Invoice, Line};
use rust_decimal::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let facturx = support::facturx();
    let deposit_date = Date::new(2026, 11, 15)?;

    let deposit =
        Invoice::deposit("FA-2026-00001", deposit_date, support::globex()).line(Line::new(
            "Acompte de 30 % sur la mission",
            dec!(1),
            dec!(500),
            dec!(20),
        ));
    facturx.prepare(&deposit)?;

    // The deposit was paid: 500 + 20 % VAT = 600, VAT included.
    let invoice = Invoice::new("F-2026-00042", support::today(), support::globex())
        .line(Line::new(
            "Mission de conseil",
            dec!(1),
            dec!(1500),
            dec!(20),
        ))
        .deducts_deposit("FA-2026-00001", Some(deposit_date), dec!(600));

    let prepared = facturx.prepare(&invoice)?;
    println!("reste à payer {}", prepared.invoice().totals.due);
    Ok(())
}
