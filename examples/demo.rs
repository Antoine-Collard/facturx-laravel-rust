//! Writes the fully loaded sample invoice as a Factur-X PDF and as a PNG of its first page into
//! `target/demo`, to look at.
//!
//! `cargo run --example demo --all-features`

mod support;

use std::fs;
use std::path::Path;

use laravel::testing::prelude::*;

fn main() -> laravel::Result<()> {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/demo");
    let resources = out.join("resources");
    fs::create_dir_all(resources.join("facturx"))?;
    fs::write(
        resources.join("facturx/invoice.typ"),
        include_str!("../templates/invoice.typ"),
    )?;

    let facturx = support::facturx();
    let invoice = support::fully_loaded();
    // Rendering reads the clock of the application it runs in.
    let app = Application::configure()
        .for_testing(out.to_str().expect("a UTF-8 path"))
        .create();
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;

    runtime.block_on(app.scope(async || {
        let pdf = facturx.pdf(&invoice).await?;
        fs::write(out.join(pdf.filename()), pdf.bytes())?;

        let png = facturx_laravel_rust::Typst::new(&resources)
            .png("facturx.invoice", facturx.prepare(&invoice)?.view())
            .await?;
        fs::write(out.join(format!("{}.png", pdf.number())), png)?;
        println!("Written to {}", out.display());
        Ok(())
    }))
}
