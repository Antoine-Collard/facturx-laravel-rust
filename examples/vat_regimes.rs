//! The VAT regimes that change what an invoice states: franchise, reverse charge, export.
//!
//! `cargo run --example vat_regimes`

mod support;

use facturx_laravel_rust::{Exemption, FacturX, Invoice, Line, Settings};
use rust_decimal::dec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Franchise en base (art. 293 B): a setting (FACTURX_VAT_FRANCHISE=true in .env). The seller
    // needs no VAT number, every line is at 0 %, and the mention is printed for you.
    let mut micro = support::seller();
    micro.vat_number = None;
    let franchise = FacturX::new(
        micro,
        Settings {
            vat_franchise: true,
            ..Settings::default()
        },
    );
    let invoice = Invoice::new("F-2026-00001", support::today(), support::globex())
        .line(Line::new("Prestation", dec!(1), dec!(1000), dec!(0)));
    let prepared = franchise.prepare(&invoice)?;
    println!("franchise: TTC {}", prepared.invoice().totals.gross_total);

    // Reverse charge: a line at 0 % outside the franchise needs an exemption on the invoice.
    let facturx = support::facturx();
    let invoice = Invoice::new("F-2026-00043", support::today(), support::globex())
        .line(Line::new(
            "Travaux de gros œuvre",
            dec!(1),
            dec!(5000),
            dec!(0),
        ))
        .exemption(Exemption::reverse_charge());
    let prepared = facturx.prepare(&invoice)?;
    println!(
        "autoliquidation: TTC {}",
        prepared.invoice().totals.gross_total
    );

    // Export outside the EU: the same shape with `Exemption::export()`.
    let invoice = Invoice::new("F-2026-00044", support::today(), support::globex())
        .line(Line::new("Matériel", dec!(2), dec!(800), dec!(0)))
        .exemption(Exemption::export());
    let prepared = facturx.prepare(&invoice)?;
    println!("export: TTC {}", prepared.invoice().totals.gross_total);
    Ok(())
}
