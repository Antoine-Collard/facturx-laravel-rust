//! File an issued PDF on the archive disk and mail it, against fakes so nothing leaves the machine.
//!
//! `cargo run --example archive_and_mail`

mod support;

use facturx_laravel_rust::{Invoice, Line, Nature};
use laravel::testing::prelude::*;
use rust_decimal::dec;

fn main() -> laravel::Result<()> {
    let facturx = support::facturx();
    let invoice = Invoice::new("F-2026-00042", support::today(), support::globex())
        .nature(Nature::Services)
        .line(Line::new("Conseil", dec!(1), dec!(450), dec!(20)));

    let dir = std::env::temp_dir();
    let app = Application::configure()
        .for_testing(dir.to_str().expect("a UTF-8 path"))
        .create();
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;

    runtime.block_on(app.scope(async || {
        let disk = laravel::storage::fake("local")?; // FACTURX_DISK, `local` by default
        let mail = laravel::mail::fake();

        let pdf = facturx.pdf(&invoice).await?;
        let path = facturx.archive(&pdf).await?; // factures/2026/F-2026-00042.pdf, never replaced
        facturx.mail(&pdf, "compta@globex.fr").await?; // the PDF attached, in French

        disk.assert_contents(&path, pdf.bytes()).await;
        mail.assert_sent_where::<laravel::mail::Message>(|sent| sent.has_to("compta@globex.fr"));
        println!("archived as {path}, mailed");
        Ok(())
    }))
}
