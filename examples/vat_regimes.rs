//! The VAT regimes that change what an invoice states: franchise, reverse charge in France and in
//! the EU, VAT on debits, export.
//!
//! `cargo run --example vat_regimes`

mod support;

use facturx_laravel_rust::{
    Address, Customer, Exemption, FacturX, Invoice, Line, Nature, Settings,
};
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
        .nature(Nature::Services)
        .line(Line::new("Prestation", dec!(1), dec!(1000), dec!(0)));
    let prepared = franchise.prepare(&invoice)?;
    println!("franchise: TTC {}", prepared.invoice().totals.gross_total);

    // Reverse charge in France (construction subcontracting): a line at 0 % outside the franchise
    // needs an exemption on the invoice.
    let facturx = support::facturx();
    let invoice = Invoice::new("F-2026-00043", support::today(), support::globex())
        .nature(Nature::Services)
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

    // A service to a business in another EU country: its VAT number, and the EU reverse charge.
    let berlin = Address::new("Friedrichstraße 10", "10117", "Berlin").in_country("DE");
    let invoice = Invoice::new(
        "F-2026-00044",
        support::today(),
        Customer::foreign_business("Muster GmbH", berlin)
            .vat_number("DE123456789")
            .email("rechnung@muster.example"),
    )
    .nature(Nature::Services)
    .line(Line::new("Audit de sécurité", dec!(2), dec!(900), dec!(0)))
    .exemption(Exemption::eu_reverse_charge());
    let prepared = facturx.prepare(&invoice)?;
    println!(
        "autoliquidation UE: TTC {}",
        prepared.invoice().totals.gross_total
    );

    // VAT on debits (FACTURX_VAT_ON_DEBITS=true): printed, and carried in the XML (BT-8), on
    // invoices of services.
    let on_debits = FacturX::new(
        support::seller(),
        Settings {
            vat_on_debits: true,
            ..Settings::default()
        },
    );
    let invoice = Invoice::new("F-2026-00045", support::today(), support::globex())
        .nature(Nature::Services)
        .line(Line::new(
            "Mission de conseil",
            dec!(1),
            dec!(900),
            dec!(20),
        ));
    let prepared = on_debits.prepare(&invoice)?;
    println!(
        "débits: BT-8 {:?}",
        prepared
            .invoice()
            .vat_point_date_code
            .as_ref()
            .map(facturx_laravel_rust::en16931::invoice::Code::as_str)
    );

    // Export of goods outside the EU, to a customer there.
    let geneva = Address::new("Rue du Rhône 1", "1204", "Genève").in_country("CH");
    let invoice = Invoice::new(
        "F-2026-00046",
        support::today(),
        Customer::foreign_business("Horlogerie Léman SA", geneva).email("compta@leman.example"),
    )
    .nature(Nature::Goods)
    .line(Line::new("Matériel", dec!(2), dec!(800), dec!(0)))
    .exemption(Exemption::export());
    let prepared = facturx.prepare(&invoice)?;
    println!("export: TTC {}", prepared.invoice().totals.gross_total);
    Ok(())
}
