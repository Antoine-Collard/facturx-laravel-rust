//! The package inside a Laravel Rust application: configuration, service, route, commands.

mod common;

use std::sync::OnceLock;
use std::{env, fs};

use facturx_laravel_rust::en16931_formats::zugferd::{self, Profile};
use facturx_laravel_rust::{
    Date, Error, FacturX, FacturXServiceProvider, Invoice, InvoicePdf, Line, Settings,
};
use laravel::container::Inject;
use laravel::foundation::ApplicationBuilder;
use laravel::http::Request;
use laravel::prelude::OrAbort as _;
use laravel::testing::prelude::*;
use rust_decimal::dec;

const ENV: [(&str, &str); 12] = [
    ("FACTURX_SELLER_NAME", "Atelier Exemple SAS"),
    ("FACTURX_SELLER_LEGAL_FORM", "SAS au capital de 10 000 €"),
    ("FACTURX_SELLER_EMAIL", "factures@atelier-exemple.fr"),
    ("FACTURX_BIC", "AGRIFRPPXXX"),
    ("FACTURX_SELLER_SIREN", "111111118"),
    ("FACTURX_SELLER_SIRET", "11111111800019"),
    ("FACTURX_SELLER_VAT_NUMBER", "FR44111111118"),
    ("FACTURX_SELLER_STREET", "12 rue des Lilas"),
    ("FACTURX_SELLER_POST_CODE", "69003"),
    ("FACTURX_SELLER_CITY", "Lyon"),
    ("FACTURX_IBAN", "FR7630006000011234567890189"),
    ("FACTURX_PAYMENT_DAYS", "45"),
];

/// A directory under the system's temporary one, removed when dropped.
struct TempDir(String);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = env::temp_dir().join(format!(
            "facturx-laravel-rust-test-{name}-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        // Forward slashes: a command line reads a backslash as an escape.
        Self(dir.to_str().unwrap().replace('\\', "/"))
    }

    fn path(&self) -> &str {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn configure(base: &str) -> ApplicationBuilder {
    Application::configure()
        .for_testing(base)
        .with_providers(|providers| {
            providers.add(FacturXServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get(
                    "/invoice",
                    async |facturx: Inject<FacturX>| -> laravel::Result<InvoicePdf> {
                        facturx.pdf(&common::invoice()).await
                    },
                );
                route.post(
                    "/invoices",
                    async |facturx: Inject<FacturX>, request: Request| -> laravel::Result<String> {
                        let body = request.content().or_abort(400)?;
                        let invoice: Invoice = serde_json::from_slice(body)
                            .map_err(|error| Error::Input(error.to_string()))?;
                        facturx.prepare(&invoice)?;
                        Ok(invoice.number)
                    },
                );
            });
        })
}

/// An application that writes nothing to its base directory: the tests that use it fake the disk.
/// A static is never dropped, so that empty directory is left behind.
fn create() -> Application {
    static BASE: OnceLock<TempDir> = OnceLock::new();
    let base = BASE.get_or_init(|| TempDir::new("app"));
    configure(base.path()).with_envs(ENV).create()
}

fn app_in(dir: &TempDir) -> Application {
    configure(dir.path()).with_envs(ENV).create()
}

/// The seller of the tests, as a fake: nothing is rendered, the invoices are only recorded.
fn fake_service() -> FacturX {
    FacturX::new(common::seller(), common::settings()).with_fake()
}

async fn render(app: &Application, facturx: &FacturX, invoice: &Invoice) -> InvoicePdf {
    app.scope(async || facturx.pdf(invoice).await.unwrap())
        .await
}

/// A Factur-X PDF that reads back as valid, carrying the invoice number.
fn assert_valid_factur_x(pdf: &InvoicePdf) {
    let inspection = FacturX::inspect(pdf.bytes());
    assert!(inspection.is_acceptable(), "{inspection}");
    let read = inspection.invoice().unwrap();
    assert_eq!(read.number.as_deref(), Some(pdf.number()));
}

#[laravel::test(app = create)]
async fn the_service_reads_the_seller_from_the_environment(app: Application) {
    let facturx = app.resolve::<FacturX>().await;

    let seller = facturx.seller().unwrap();
    assert_eq!(seller.name, "Atelier Exemple SAS");
    assert_eq!(seller.address.city, "Lyon");
    assert_eq!(facturx.settings().payment_days, 45);
}

#[laravel::test(app = create)]
async fn a_route_returns_the_pdf_under_its_invoice_number(app: Application) {
    let response = app.get("/invoice").await;

    response
        .assert_ok()
        .assert_header("content-type", "application/pdf")
        .assert_header(
            "content-disposition",
            "inline; filename=\"F-2026-00042.pdf\"",
        );
    assert!(response.text().starts_with("%PDF-"));
}

#[laravel::test(app = create)]
async fn the_pdf_is_a_factur_x_invoice_that_reads_back_as_valid(app: Application) {
    let facturx = app.resolve::<FacturX>().await;
    let pdf = render(&app, &facturx, &common::invoice()).await;

    assert_eq!(pdf.filename(), "F-2026-00042.pdf");
    let extracted = zugferd::extract(pdf.bytes(), &zugferd::Limits::default()).unwrap();
    assert_eq!(extracted.profile, Profile::En16931);
    assert_eq!(extracted.filename, "factur-x.xml");
    assert!(
        extracted.divergence.is_empty(),
        "{:?}",
        extracted.divergence
    );
    assert_valid_factur_x(&pdf);
    let read = FacturX::inspect(pdf.bytes()).into_result().unwrap();
    assert_eq!(read.totals.gross_total.to_string(), "1751.88");
}

#[laravel::test(app = create)]
async fn a_fully_loaded_invoice_renders_and_reads_back_valid(app: Application) {
    let facturx = app.resolve::<FacturX>().await;

    let pdf = render(&app, &facturx, &common::fully_loaded()).await;

    assert_valid_factur_x(&pdf);
}

#[laravel::test(app = create)]
async fn a_credit_note_renders_and_reads_back_valid(app: Application) {
    let facturx = app.resolve::<FacturX>().await;

    let pdf = render(&app, &facturx, &common::credit_note()).await;

    assert_eq!(pdf.filename(), "A-2026-00001.pdf");
    assert_valid_factur_x(&pdf);
}

#[laravel::test(app = create)]
async fn a_final_invoice_after_two_deposits_names_both_in_its_pdf_and_reads_back(app: Application) {
    let facturx = app.resolve::<FacturX>().await;
    let last = common::single_line("F-2026-00121", dec!(1000))
        .deducts_deposit(
            "FA-2026-00001",
            common::date("2026-10-15"),
            dec!(200),
            dec!(20),
        )
        .deducts_deposit(
            "FA-2026-00002",
            common::date("2026-11-15"),
            dec!(300),
            dec!(20),
        );

    let pdf = render(&app, &facturx, &last).await;

    assert_valid_factur_x(&pdf);
    let read = FacturX::inspect(pdf.bytes());
    let numbers: Vec<&str> = read
        .invoice()
        .unwrap()
        .preceding_invoices
        .iter()
        .map(|p| p.reference.as_str())
        .collect();
    assert_eq!(numbers, ["FA-2026-00001", "FA-2026-00002"]);
}

#[laravel::test(app = create)]
async fn a_deposit_invoice_renders_and_reads_back_valid(app: Application) {
    let facturx = app.resolve::<FacturX>().await;

    let pdf = render(&app, &facturx, &common::deposit()).await;

    assert_eq!(pdf.filename(), "FA-2026-00001.pdf");
    assert_valid_factur_x(&pdf);
}

#[laravel::test(app = create)]
async fn a_pdf_already_carrying_an_invoice_cannot_carry_another(app: Application) {
    let facturx = app.resolve::<FacturX>().await;
    let pdf = render(&app, &facturx, &common::invoice()).await;

    let error = facturx.embed(pdf.bytes(), &common::invoice()).unwrap_err();

    assert!(matches!(error, Error::Embed(_)), "{error}");
}

#[laravel::test]
async fn an_unconfigured_seller_is_named_when_an_invoice_is_issued() {
    let dir = TempDir::new("unconfigured");
    let app = configure(dir.path()).create();
    let facturx = app.resolve::<FacturX>().await;

    let error = facturx.prepare(&common::invoice()).unwrap_err();

    assert!(
        matches!(&error, Error::SellerNotConfigured(missing) if missing.contains(&"FACTURX_SELLER_NAME")),
        "{error}"
    );
    assert!(error.to_string().contains("FACTURX_SELLER_NAME"), "{error}");
}

async fn boot_error(dir: &TempDir, env: [(&str, &str); 1]) -> String {
    configure(dir.path())
        .with_envs(env)
        .create()
        .boot()
        .await
        .expect_err("booting should fail")
        .to_string()
}

#[laravel::test]
async fn an_invalid_siren_stops_the_application_from_booting() {
    let dir = TempDir::new("invalid-siren");

    let error = boot_error(&dir, [("FACTURX_SELLER_SIREN", "123456789")]).await;

    assert!(error.contains("n'est pas un SIREN valide"), "{error}");
}

#[laravel::test]
async fn an_invalid_siret_stops_the_application_from_booting() {
    let dir = TempDir::new("invalid-siret");

    let error = boot_error(&dir, [("FACTURX_SELLER_SIRET", "11111111800075")]).await;

    assert!(error.contains("n'est pas un SIRET valide"), "{error}");
}

#[laravel::test]
async fn an_invalid_iban_stops_the_application_from_booting() {
    let dir = TempDir::new("invalid-iban");

    let error = boot_error(&dir, [("FACTURX_IBAN", "FR7630006000011234567890188")]).await;

    assert!(error.contains("n'est pas un IBAN valide"), "{error}");
}

#[laravel::test]
async fn an_invalid_sepa_creditor_id_stops_the_application_from_booting() {
    let dir = TempDir::new("invalid-creditor-id");

    let error = boot_error(&dir, [("FACTURX_SEPA_CREDITOR_ID", "FR73ZZZ123456")]).await;

    assert!(
        error.contains("[FX-BOOT-CREDITOR-ID] FACTURX_SEPA_CREDITOR_ID"),
        "{error}"
    );
}

#[laravel::test]
async fn a_prefix_that_cannot_start_a_number_stops_the_application_from_booting() {
    let dir = TempDir::new("invalid-prefix");

    let error = boot_error(&dir, [("FACTURX_CREDIT_NOTE_PREFIX", "AV.")]).await;

    assert!(
        error.contains("[FX-BOOT-PREFIX] FACTURX_CREDIT_NOTE_PREFIX"),
        "{error}"
    );
}

#[laravel::test]
async fn blank_identifiers_do_not_stop_the_application_from_booting() {
    let dir = TempDir::new("blank-identifiers");

    configure(dir.path())
        .with_envs([("FACTURX_SELLER_SIREN", ""), ("FACTURX_SELLER_SIRET", "  ")])
        .create()
        .boot()
        .await
        .expect("a blank value is left to the seller check");
}

#[laravel::test]
async fn a_valid_configuration_boots() {
    let dir = TempDir::new("valid-configuration");

    app_in(&dir).boot().await.expect("booting should succeed");
}

fn published_template(dir: &TempDir) -> String {
    format!("{}/resources/pdf/facturx/invoice.typ", dir.path())
}

#[laravel::test]
async fn publishing_the_template_never_overwrites_a_copy() {
    let dir = TempDir::new("publish");
    let app = app_in(&dir);
    let published = published_template(&dir);

    app.command("facturx:template").await.assert_successful();
    assert_eq!(
        fs::read_to_string(&published).unwrap(),
        include_str!("../templates/invoice.typ")
    );

    fs::write(&published, "edited").unwrap();
    app.command("facturx:template").await.assert_failed();
    assert_eq!(fs::read_to_string(&published).unwrap(), "edited");
}

#[laravel::test]
async fn a_published_template_that_does_not_compile_fails_the_render() {
    let dir = TempDir::new("broken");
    let app = app_in(&dir);
    app.command("facturx:template").await.assert_successful();
    let published = published_template(&dir);
    let source = fs::read_to_string(&published).unwrap();
    fs::write(
        &published,
        format!("{source}\n#undefined_in_the_published_template"),
    )
    .unwrap();
    let facturx = app.resolve::<FacturX>().await;

    let error = app
        .scope(async || facturx.pdf(&common::invoice()).await.unwrap_err())
        .await;

    assert!(
        error
            .to_string()
            .contains("undefined_in_the_published_template"),
        "{error}"
    );
}

#[laravel::test]
async fn an_edited_published_template_is_the_one_rendered() {
    let dir = TempDir::new("edited");
    let app = app_in(&dir);
    app.command("facturx:template").await.assert_successful();
    let published = published_template(&dir);
    let source = fs::read_to_string(&published).unwrap();
    let edited = source.replace("Facturé à", "Client facturé");
    assert_ne!(edited, source, "the template has this label");
    fs::write(&published, edited).unwrap();
    let facturx = app.resolve::<FacturX>().await;

    let pdf = render(&app, &facturx, &common::invoice()).await;

    assert_valid_factur_x(&pdf);
}

#[laravel::test]
async fn a_custom_template_must_exist_and_is_where_publishing_puts_it() {
    let dir = TempDir::new("custom");
    let app = configure(dir.path())
        .with_envs(ENV)
        .with_envs([("FACTURX_TEMPLATE", "invoices.facture")])
        .create();
    let facturx = app.resolve::<FacturX>().await;

    let error = app
        .scope(async || facturx.pdf(&common::invoice()).await.unwrap_err())
        .await;
    assert!(error.to_string().contains("introuvable"), "{error}");

    app.command("facturx:template").await.assert_successful();
    assert!(fs::metadata(format!("{}/resources/pdf/invoices/facture.typ", dir.path())).is_ok());

    let pdf = render(&app, &facturx, &common::invoice()).await;
    assert_valid_factur_x(&pdf);
}

#[laravel::test]
async fn a_custom_template_needs_the_applications_resources() {
    let facturx = FacturX::new(
        common::seller(),
        Settings {
            template: "invoices.facture".to_owned(),
            ..common::settings()
        },
    );

    let error = facturx.pdf(&common::invoice()).await.unwrap_err();

    assert!(error.to_string().contains("resources/pdf"), "{error}");
}

#[laravel::test(app = create)]
async fn an_archived_pdf_reads_back_from_the_faked_disk_as_an_acceptable_invoice(app: Application) {
    let facturx = app.resolve::<FacturX>().await;

    app.scope(async || {
        let disk = laravel::storage::fake("local").unwrap();
        let pdf = facturx.pdf(&common::invoice()).await.unwrap();
        let path = facturx.archive(&pdf).await.unwrap();

        let bytes = disk.get(&path).await.unwrap();

        assert!(FacturX::inspect(&bytes).is_acceptable());
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_issued_pdf_is_archived_under_its_year_and_never_replaced(app: Application) {
    let facturx = fake_service();

    app.scope(async || {
        let disk = laravel::storage::fake("local").unwrap();
        let pdf = facturx.pdf(&common::invoice()).await.unwrap();

        let path = facturx.archive(&pdf).await.unwrap();

        assert_eq!(path, "factures/2026/F-2026-00042.pdf");
        disk.assert_contents(&path, pdf.bytes()).await;
        let again = facturx.archive(&pdf).await.unwrap_err();
        assert!(again.to_string().contains("déjà archivée"), "{again}");

        let next_year = Invoice::new(
            "F-2027-00001",
            common::date("2027-01-04"),
            common::customer(),
        )
        .nature(facturx_laravel_rust::Nature::Services)
        .line(Line::new("Conseil", dec!(1), dec!(100), dec!(20)));
        let pdf = facturx.pdf(&next_year).await.unwrap();
        assert_eq!(
            facturx.archive(&pdf).await.unwrap(),
            "factures/2027/F-2027-00001.pdf"
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_mail_attaches_the_pdf_and_names_the_kind_of_document(app: Application) {
    let facturx = fake_service();
    // (document, subject, what the body says, whether it states a due date)
    let cases = [
        (
            common::invoice(),
            "Facture F-2026-00042 — Atelier Exemple SAS",
            "ci-joint la facture n° F-2026-00042 du 02/12/2026, d'un montant de 1\u{a0}751,88\u{a0}€, à régler au plus tard le 01/01/2027.",
            true,
        ),
        (
            common::credit_note(),
            "Avoir A-2026-00001 — Atelier Exemple SAS",
            "ci-joint l'avoir n° A-2026-00001 du 10/12/2026, d'un montant de 120,00\u{a0}€.",
            false,
        ),
        (
            common::invoice()
                .paid(dec!(1751.88))
                .due(common::date("2026-11-30")),
            "Facture F-2026-00042 — Atelier Exemple SAS",
            "ci-joint la facture n° F-2026-00042 du 02/12/2026, d'un montant de 1\u{a0}751,88\u{a0}€, réglée le 30/11/2026.",
            false,
        ),
        (
            common::deposit(),
            "Facture d'acompte FA-2026-00001 — Atelier Exemple SAS",
            "ci-joint la facture d'acompte n° FA-2026-00001 du 15/11/2026, d'un montant de 600,00\u{a0}€, à régler au plus tard le 15/12/2026.",
            true,
        ),
    ];

    app.scope(async || {
        let mail = laravel::mail::fake();
        for (document, subject, says, has_due_date) in &cases {
            let pdf = facturx.pdf(document).await.unwrap();

            facturx.mail(&pdf, "compta@globex.fr").await.unwrap();

            mail.assert_sent_where::<laravel::mail::Message>(|sent| {
                let attachment = &sent.attachments()[0];
                sent.has_to("compta@globex.fr")
                    && sent.subject() == *subject
                    && sent.text().is_some_and(|text| {
                        text.contains(*says)
                            && text.contains("à régler au plus tard") == *has_due_date
                    })
                    && attachment.file_name() == pdf.filename()
                    && attachment.mime_type() == "application/pdf"
            });
        }
    })
    .await;
}

#[laravel::test(app = create)]
async fn replies_to_a_mail_go_to_the_seller_when_it_has_an_address(app: Application) {
    let with_email = fake_service();
    let without_email = FacturX::fake();

    app.scope(async || {
        let mail = laravel::mail::fake();
        let pdf = with_email.pdf(&common::invoice()).await.unwrap();

        with_email.mail(&pdf, "compta@globex.fr").await.unwrap();
        without_email.mail(&pdf, "compta@globex.fr").await.unwrap();

        let sent = mail.sent::<laravel::mail::Message>();
        assert_eq!(
            sent[0]
                .reply_to()
                .iter()
                .map(laravel::mail::Address::email)
                .collect::<Vec<_>>(),
            ["factures@atelier-exemple.fr"]
        );
        assert_eq!(sent[1].reply_to(), []);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_fake_records_what_the_application_issues(app: Application) {
    let facturx = app.swap(FacturX::fake());

    app.get("/invoice").await.assert_ok();

    facturx.assert_issued_count(1);
    facturx.assert_issued(|invoice| invoice.customer.name == "Globex SAS");
}

#[laravel::test]
async fn a_fake_renders_an_empty_pdf_and_records_the_invoice() {
    let facturx = FacturX::fake();

    let pdf = facturx.pdf(&common::invoice()).await.unwrap();

    assert_eq!(pdf.bytes(), b"");
    assert_eq!(pdf.number(), "F-2026-00042");
    facturx.assert_issued_count(1);
}

fn body(invoice: &Invoice) -> String {
    serde_json::to_string(invoice).unwrap()
}

#[laravel::test(app = create)]
async fn a_route_reads_an_invoice_from_the_request_body(app: Application) {
    app.swap(FacturX::fake());

    let response = app
        .post("/invoices")
        .header("content-type", "application/json")
        .body(body(&common::invoice()))
        .await;

    response.assert_ok();
    assert_eq!(response.text(), "F-2026-00042");
}

#[laravel::test(app = create)]
async fn a_body_that_is_not_an_invoice_answers_422(app: Application) {
    app.swap(FacturX::fake());

    let response = app
        .post("/invoices")
        .header("content-type", "application/json")
        .body(r#"{"number": "F-1", "deposit": 1}"#)
        .await;

    response.assert_status(422);
}

#[laravel::test(app = create)]
async fn a_refused_invoice_answers_422_and_names_the_rule(app: Application) {
    app.swap(FacturX::fake());
    let mut invoice = common::invoice();
    invoice.customer.siren = Some("443061842".to_owned());

    let response = app
        .post("/invoices")
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .body(body(&invoice))
        .await;

    response.assert_status(422);
    assert!(
        response.text().contains("FR-BUYER-SIREN"),
        "{}",
        response.text()
    );
}

#[laravel::test]
async fn an_unconfigured_seller_answers_500() {
    let dir = TempDir::new("unconfigured-route");
    let app = configure(dir.path()).create();

    app.post("/invoices")
        .header("content-type", "application/json")
        .body(body(&common::invoice()))
        .await
        .assert_status(500);
}

#[laravel::test]
async fn today_follows_the_clock_of_the_application() {
    let app = create();
    app.travel_to(
        "2027-03-04T10:00:00Z"
            .parse::<laravel::time::Timestamp>()
            .unwrap(),
    );

    app.scope(async || {
        assert_eq!(
            facturx_laravel_rust::today(),
            Date::new(2027, 3, 4).unwrap()
        );
    })
    .await;
}

#[laravel::test]
async fn today_is_the_date_in_paris_not_in_utc() {
    let app = create();
    // 23:30 UTC on 31 December is 00:30 on 1 January in Paris.
    app.travel_to(
        "2026-12-31T23:30:00Z"
            .parse::<laravel::time::Timestamp>()
            .unwrap(),
    );

    app.scope(async || {
        assert_eq!(
            facturx_laravel_rust::today(),
            Date::new(2027, 1, 1).unwrap()
        );
    })
    .await;
}

#[test]
fn a_fake_lists_the_invoices_in_the_order_they_were_issued() {
    let facturx = FacturX::fake();

    for number in ["F-1", "F-2", "F-3"] {
        facturx
            .xml(&common::single_line(number, dec!(100)))
            .unwrap();
    }

    let numbers: Vec<_> = facturx.issued().into_iter().map(|i| i.number).collect();
    assert_eq!(numbers, ["F-1", "F-2", "F-3"]);
}

#[test]
fn a_fake_still_refuses_an_invoice_that_would_be_refused() {
    let facturx = FacturX::fake();
    let mut no_siren = common::invoice();
    no_siren.customer.siren = None;

    assert!(facturx.xml(&no_siren).is_err());
    facturx.assert_nothing_issued();
    assert!(facturx.xml(&common::invoice()).is_ok());
    facturx.assert_issued_count(1);
}

#[test]
#[should_panic(expected = "FacturX is not faked")]
fn what_a_service_issued_can_only_be_read_from_a_fake() {
    let _ = common::facturx().issued();
}

#[laravel::test]
async fn the_check_command_accepts_an_issued_invoice_and_refuses_a_broken_one() {
    let dir = TempDir::new("check");
    let app = app_in(&dir);
    let facturx = app.resolve::<FacturX>().await;

    let good = format!("{}/good.xml", dir.path());
    fs::write(&good, facturx.xml(&common::invoice()).unwrap()).unwrap();
    app.command(&format!("facturx:check {good}"))
        .await
        .assert_successful();

    let bad = format!("{}/bad.xml", dir.path());
    fs::write(
        &bad,
        facturx
            .xml(&common::invoice())
            .unwrap()
            .replace("222222226", "443061842"),
    )
    .unwrap();
    app.command(&format!("facturx:check {bad}"))
        .await
        .assert_failed();
}

#[laravel::test]
async fn the_skill_installs_once_and_force_replaces_it() {
    let dir = TempDir::new("skill");
    let app = app_in(&dir);
    let root = format!("{}/.agents/skills/factur-x-invoicing", dir.path());
    let skill = format!("{root}/SKILL.md");

    app.command("facturx:skill").await.assert_successful();
    assert!(
        fs::read_to_string(&skill)
            .unwrap()
            .contains("name: factur-x-invoicing")
    );
    assert!(fs::metadata(format!("{root}/references/errors.md")).is_ok());

    app.command("facturx:skill").await.assert_failed();

    fs::write(&skill, "edited").unwrap();
    app.command("facturx:skill --force")
        .await
        .assert_successful();
    assert!(
        fs::read_to_string(&skill)
            .unwrap()
            .contains("name: factur-x-invoicing")
    );
}

#[laravel::test]
async fn the_docs_command_prints_where_the_pages_are() {
    let dir = TempDir::new("docs");
    let app = app_in(&dir);

    app.command("facturx:docs --path").await.assert_successful();
}
