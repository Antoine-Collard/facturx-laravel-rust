//! Render the Factur-X PDF and read it back. Rendering runs inside an application: the clock
//! belongs to it. In a handler, `facturx.pdf(&invoice).await` is the whole call.
//!
//! The PDF is written to `target/examples`.
//!
//! `cargo run --example pdf`

mod support;

use facturx_laravel_rust::{FacturX, Invoice, Line, Nature};
use laravel::testing::prelude::*;
use rust_decimal::dec;

fn main() -> laravel::Result<()> {
    let facturx = support::facturx();
    let invoice = Invoice::new("F-2026-00042", support::today(), support::globex())
        .nature(Nature::Services)
        .line(Line::new(
            "Accompagnement, décembre",
            dec!(1),
            dec!(1500),
            dec!(20),
        ));

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/examples");
    std::fs::create_dir_all(&dir)?;
    let app = Application::configure()
        .for_testing(dir.to_str().expect("a UTF-8 path"))
        .create();
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;

    runtime.block_on(app.scope(async || {
        let pdf = facturx.pdf(&invoice).await?;
        let path = dir.join(pdf.filename());
        std::fs::write(&path, pdf.bytes())?;

        let inspection = FacturX::inspect(pdf.bytes());
        println!(
            "{} written, acceptable: {}",
            path.display(),
            inspection.is_acceptable()
        );
        Ok(())
    }))
}
