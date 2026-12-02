//! Inspect a received invoice: Factur-X or `ZUGFeRD` PDF, CII or UBL XML.
//!
//! `cargo run --example receive` (a sample invoice is produced, then read back)

mod support;

use facturx_laravel_rust::{FacturX, Invoice, Line, Nature};
use rust_decimal::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let invoice = Invoice::new("F-2026-00042", support::today(), support::globex())
        .nature(Nature::Services)
        .line(Line::new("Conseil", dec!(1), dec!(450), dec!(20)));
    let bytes = support::facturx().xml(&invoice)?.into_bytes(); // stands for fs::read(path)

    let inspection = FacturX::inspect(&bytes);
    println!("{inspection}"); // the EN 16931 report, then the French findings with their codes

    match inspection.into_result() {
        Ok(read) => println!("acceptable: {:?}", read.number),
        Err(inspection) => println!("refused, {} French finding(s)", inspection.french.len()),
    }
    Ok(())
}
