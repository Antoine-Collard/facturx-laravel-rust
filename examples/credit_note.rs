//! Correct an issued invoice with a credit note (*avoir*, type 381).
//!
//! `cargo run --example credit_note`

mod support;

use facturx_laravel_rust::{Date, Invoice, Line, Nature};
use rust_decimal::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let facturx = support::facturx();

    let credit_note = Invoice::credit_note(
        "A-2026-00001",
        Date::new(2026, 12, 10)?,
        support::globex(),
        "F-2026-00042",   // the invoice it corrects
        support::today(), // and its date, required by the French flow
    )
    .nature(Nature::Services)
    // Positive amounts: the document type says the amount is owed to the customer.
    .line(Line::new(
        "Remise commerciale",
        dec!(1),
        dec!(100),
        dec!(20),
    ));

    let prepared = facturx.prepare(&credit_note)?;
    println!(
        "avoir {}, TTC {}",
        credit_note.number,
        prepared.invoice().totals.gross_total
    );
    Ok(())
}
