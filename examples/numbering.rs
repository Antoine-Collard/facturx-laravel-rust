//! Gap-free numbers: take the number in the transaction that saves the invoice. Runs on an
//! in-memory SQLite database migrated with the `migrate` command, the setup of `tests/numbering.rs`.
//!
//! `cargo run --example numbering --features database`

mod support;

use facturx_laravel_rust::{FacturX, FacturXServiceProvider, Invoice, Kind, Line, Nature};
use laravel::db::{self, values};
use laravel::testing::prelude::*;
use rust_decimal::dec;

/// A handler body: the number, the checks and the row stand or fall together. The invoice is
/// checked before the transaction commits, so an invoice the rules refuse gives its number back.
///
/// # Errors
///
/// When the invoice is refused, the database fails or the `facturx_sequences` migration has not
/// run.
pub async fn create_invoice(facturx: &FacturX, order_id: i64) -> laravel::Result<Invoice> {
    let date = support::today();
    db::transaction(async |_| {
        let number = facturx.next_number(Kind::Invoice, date).await?; // F-2026-00001, then 00002...
        let invoice = Invoice::new(number, date, support::globex())
            .nature(Nature::Services)
            .line(Line::new("Conseil", dec!(1), dec!(450), dec!(20)));
        facturx.prepare(&invoice)?; // refused here: rolled back, number given back
        db::table("invoices")
            .insert(values! { number: invoice.number.clone(), order_id: order_id })
            .await?;
        Ok(invoice)
    })
    .await
}

fn main() -> laravel::Result<()> {
    let app = Application::configure()
        .for_testing("")
        .with_envs([("DATABASE_URL", "sqlite::memory:")])
        .with_providers(|providers| {
            providers.add(FacturXServiceProvider);
        })
        .create();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()?;

    runtime.block_on(async {
        app.command("migrate").await.assert_successful();
        let facturx = support::facturx();
        app.scope(async || {
            db::transaction(async |tx| {
                tx.query(
                    "CREATE TABLE invoices (number VARCHAR(32) NOT NULL, order_id BIGINT NOT NULL)",
                )
                .statement()
                .await?;
                Ok(())
            })
            .await?;
            for order_id in [7, 8] {
                let invoice = create_invoice(&facturx, order_id).await?;
                println!("order {order_id}: {}", invoice.number);
            }
            Ok(())
        })
        .await
    })
}
