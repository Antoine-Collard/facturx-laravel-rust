//! Issue an invoice: check it, read its totals, get its CII XML. No application needed.
//!
//! `cargo run --example issue`

mod support;

use facturx_laravel_rust::{Invoice, Line, Nature};
use rust_decimal::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let facturx = support::facturx();

    let invoice = Invoice::new("F-2026-00042", support::today(), support::globex())
        .line(Line::new("Accompagnement stratégique", dec!(3), dec!(450), dec!(20)).unit("DAY"))
        .line(Line::new(
            "Livre blanc imprimé",
            dec!(10),
            dec!(12.50),
            dec!(5.5),
        ))
        // Mandatory. Mixed: the books are a sale of their own, not part of the service; a good
        // that only goes with a service (a part fitted during a repair) follows the service.
        .nature(Nature::Mixed)
        .purchase_order("BC-7781");

    // Every French and EN 16931 check runs here; an invoice that fails is never produced.
    let prepared = facturx.prepare(&invoice)?;
    let totals = &prepared.invoice().totals;
    let vat = totals
        .vat_total
        .map_or_else(|| "0".to_owned(), |vat| vat.into_decimal().to_string());
    println!(
        "HT {} / TVA {vat} / TTC {}",
        totals.taxable_total.into_decimal(),
        totals.gross_total.into_decimal()
    );
    println!("{} octets de XML CII", prepared.xml().len());
    Ok(())
}
