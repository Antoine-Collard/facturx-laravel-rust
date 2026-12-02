//! `FacturX::fake()`: the checks run for real, nothing is rendered, what was issued is recorded.
//! In an application test, `let facturx = app.swap(FacturX::fake());` does the same for the
//! service a handler injects.
//!
//! `cargo run --example fake`

mod support;

use facturx_laravel_rust::{FacturX, Invoice, Line, Nature};
use rust_decimal::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let facturx = FacturX::fake(); // a sample seller; `.with_fake()` keeps your own
    facturx.assert_nothing_issued();

    let invoice = Invoice::new("F-2026-00042", support::today(), support::globex())
        .nature(Nature::Services)
        .line(Line::new("Conseil", dec!(1), dec!(450), dec!(20)));
    facturx.xml(&invoice)?; // `pdf`, `xml` and `embed` record; `prepare` alone does not

    facturx.assert_issued_count(1);
    facturx.assert_issued(|issued| issued.customer.name == "Globex SAS");
    println!("{} invoice(s) recorded", facturx.issued().len());
    Ok(())
}
