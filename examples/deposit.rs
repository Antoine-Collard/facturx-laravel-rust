//! A deposit invoice (type 386), then the final invoice that deducts it.
//!
//! `cargo run --example deposit`

mod support;

use facturx_laravel_rust::{Date, Invoice, Line, Nature};
use rust_decimal::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let facturx = support::facturx();
    let deposit_date = Date::new(2026, 11, 15)?;

    let deposit = Invoice::deposit("FA-2026-00001", deposit_date, support::globex())
        .nature(Nature::Services)
        .line(Line::new(
            "Acompte de 30 % sur la mission",
            dec!(1),
            dec!(500),
            dec!(20),
        ));
    facturx.prepare(&deposit)?;

    // The deposit comes back as a line of −500 € at 20 %: the final invoice charges 1 000 €
    // excluding VAT and 200 € of VAT, the VAT not yet invoiced, and asks for 1 200 €.
    let invoice = Invoice::new("F-2026-00042", support::today(), support::globex())
        .nature(Nature::Services)
        .line(Line::new(
            "Mission de conseil",
            dec!(1),
            dec!(1500),
            dec!(20),
        ))
        .deducts_deposit("FA-2026-00001", deposit_date, dec!(500), dec!(20));

    let prepared = facturx.prepare(&invoice)?;
    let totals = &prepared.invoice().totals;
    println!(
        "HT {}, TVA {}, reste à payer {}",
        totals.taxable_total,
        totals.vat_total.expect("an invoice with VAT"),
        totals.due
    );
    Ok(())
}
