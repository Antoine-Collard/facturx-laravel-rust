//! The shop's billing, from the order to the life-cycle statuses, against a plateforme agréée
//! faked from the AFNOR XP Z12-013 norm.

use app::models::Invoice;
use facturx_laravel_rust::FacturX;
use facturx_laravel_rust::status::Status;
use laravel::http::client::{self, Request};
use laravel::testing::prelude::*;
use laravel::time::ZonedDateTime;
use serde_json::Value;

const FLOWS: &str = "api.pa.test/flow-service/v1/flows";

/// A migrated, seeded database, on 4 December 2026.
async fn ready(app: &Application) {
    let today: ZonedDateTime = "2026-12-04T10:00:00+01:00[Europe/Paris]".parse().unwrap();
    app.travel_to(today);
    app.command("migrate").await.assert_successful();
    app.command("db:seed").await.assert_successful();
}

fn submitted(flow_id: &str) -> client::FakeResponse {
    client::response()
        .status(202)
        .json(json!({ "flowId": flow_id, "submittedAt": "2026-12-04T09:00:00Z" }))
}

#[laravel::test(app = app::testing::create_with_platform)]
async fn an_order_is_invoiced_archived_and_sent(app: Application) {
    ready(&app).await;
    let _disk = laravel::storage::fake("local").unwrap();
    let http = client::fake().with(FLOWS, submitted("flow-1"));

    // 3 × 450 + 800 = 2 150 before VAT, 2 580 with it.
    app.post("/api/orders/1/invoice")
        .await
        .assert_ok()
        .assert_json(json!({
            "number": "F-2026-00001",
            "total_cents": 258_000,
            "flow_id": "flow-1",
        }));

    // Sent as the norm says: a multipart flow named after the invoice, tracked by its number.
    http.assert_sent(|request: &Request| {
        let info = request.files().iter().find(|f| f.name() == "flowInfo");
        let info: Value = info.map_or(Value::Null, |f| {
            serde_json::from_slice(f.contents()).unwrap()
        });
        info["name"] == "F-2026-00001.pdf"
            && info["flowSyntax"] == "Factur-X"
            && info["trackingId"] == "F-2026-00001"
    });

    // The archived PDF is served as issued: a Factur-X that carries its XML.
    let served = app.get("/api/invoices/F-2026-00001/pdf").await;
    served
        .assert_ok()
        .assert_header("content-type", "application/pdf");
    assert!(served.text().starts_with("%PDF-"));
    let issued = Invoice::query()
        .filter(Invoice::number.eq("F-2026-00001"))
        .first()
        .await
        .unwrap()
        .unwrap();
    let facturx = app.resolve::<FacturX>().await;
    let pdf = app::billing::archived(&facturx, &issued).await.unwrap();
    let inspection = FacturX::inspect(&pdf);
    assert!(inspection.is_acceptable(), "{inspection}");

    // Asking again returns the same invoice: the order is invoiced once.
    app.post("/api/orders/1/invoice")
        .await
        .assert_ok()
        .assert_json(json!({ "number": "F-2026-00001" }));
}

#[laravel::test(app = app::testing::create_with_platform)]
async fn an_invoice_the_platform_refuses_is_still_issued_and_sent_again_later(app: Application) {
    ready(&app).await;
    let _disk = laravel::storage::fake("local").unwrap();
    // The answer SUPER PDP's sandbox gives when the seller is not the session's company.
    let _http = client::fake().with(
        FLOWS,
        client::sequence()
            .push(client::response().status(400).json(json!({
                "errorCode": "CREATE_ERROR",
                "errorMessage": "L'entreprise liée à cette session ne correspond pas au vendeur",
            })))
            .push(submitted("flow-2")),
    );

    // Issued, archived and numbered: only the sending failed, and it was reported.
    app.post("/api/orders/1/invoice")
        .await
        .assert_ok()
        .assert_json(json!({ "number": "F-2026-00001", "flow_id": null }));

    // Asking again sends it, under the same number.
    app.post("/api/orders/1/invoice")
        .await
        .assert_ok()
        .assert_json(json!({ "number": "F-2026-00001", "flow_id": "flow-2" }));
}

#[laravel::test(app = app::testing::create_with_platform)]
async fn a_sale_to_a_private_person_is_not_e_invoiced(app: Application) {
    ready(&app).await;
    let _disk = laravel::storage::fake("local").unwrap();
    let http = client::fake().with(FLOWS, submitted("flow-1"));

    app.post("/api/orders/2/invoice")
        .await
        .assert_ok()
        .assert_json(json!({ "number": "F-2026-00001", "flow_id": null }));
    http.assert_nothing_sent();
}

#[laravel::test(app = app::testing::create)]
async fn an_invoice_the_french_rules_refuse_keeps_no_number(app: Application) {
    ready(&app).await;
    let _disk = laravel::storage::fake("local").unwrap();
    // A SIREN whose check digit is wrong.
    laravel::db::query!("UPDATE customers SET siren = '222222227' WHERE id = 1")
        .update()
        .await
        .unwrap();

    app.post("/api/orders/1/invoice").await.assert_status(422);

    // The number was given back: the next invoice takes it, and the series keeps no gap.
    app.post("/api/orders/2/invoice")
        .await
        .assert_ok()
        .assert_json(json!({ "number": "F-2026-00001" }));
}

#[laravel::test(app = app::testing::create_with_platform)]
async fn a_paid_invoice_of_services_is_declared_collected(app: Application) {
    ready(&app).await;
    let _disk = laravel::storage::fake("local").unwrap();
    let http = client::fake().with(FLOWS, submitted("flow-1"));
    app.post("/api/orders/1/invoice").await.assert_ok();

    app.post("/api/invoices/F-2026-00001/payments")
        .json(json!({ "paid_on": "2026-12-10" }))
        .await
        .assert_ok()
        .assert_json(json!({ "paid_on": "2026-12-10" }));

    // « Encaissée » (212), the amount collected at 20 %, VAT included.
    http.assert_sent(|request: &Request| {
        let file = request.files().iter().find(|f| f.name() == "file");
        file.is_some_and(|f| {
            let cdar = String::from_utf8_lossy(f.contents());
            cdar.contains("<ram:ProcessConditionCode>212</ram:ProcessConditionCode>")
                && cdar.contains("<ram:ValueAmount currencyID=\"EUR\">2580.00</ram:ValueAmount>")
                && cdar.contains("<ram:GlobalID schemeID=\"0238\">0042</ram:GlobalID>")
        })
    });
}

#[laravel::test(app = app::testing::create_with_platform)]
async fn the_sync_brings_back_supplier_invoices_and_statuses(app: Application) {
    ready(&app).await;
    let _disk = laravel::storage::fake("local").unwrap();
    // The buyer refuses the shop's invoice, and a supplier sends one: built here with the package.
    let facturx = app.resolve::<FacturX>().await;
    let issued_http = client::fake().with(FLOWS, submitted("flow-1"));
    app.post("/api/orders/1/invoice").await.assert_ok();
    drop(issued_http);

    let issued = Invoice::query()
        .filter(Invoice::number.eq("F-2026-00001"))
        .first()
        .await
        .unwrap()
        .unwrap();
    let pdf = app::billing::archived(&facturx, &issued).await.unwrap();
    let inspection = FacturX::inspect(&pdf);
    let refusal = Status::refused(
        inspection.invoice().unwrap(),
        facturx_laravel_rust::Date::new(2026, 12, 5).unwrap(),
        "TX_TVA_ERR",
        "Le taux de TVA de l'atelier est faux.",
    )
    .platform("0099")
    .xml()
    .unwrap();

    let _http = client::fake()
        .with(
            "api.pa.test/flow-service/v1/flows/search",
            client::sequence()
                // The supplier invoices: the shop's own PDF stands in for one.
                .push(json!({ "results": [flow("in-1", "SupplierInvoice")] }))
                // The statuses.
                .push(json!({ "results": [flow("st-1", "CustomerInvoiceLC")] })),
        )
        .with(
            "api.pa.test/flow-service/v1/flows/in-1*",
            client::response().body(pdf.clone()),
        )
        .with(
            "api.pa.test/flow-service/v1/flows/st-1*",
            client::response().body(refusal),
        );

    app.post("/api/platform/sync")
        .await
        .assert_ok()
        .assert_json(json!({ "invoices": 1, "statuses": 1 }));

    app.get("/api/received-invoices")
        .await
        .assert_json(json!([{ "number": "F-2026-00001", "acceptable": true }]));
    app.get("/api/invoices").await.assert_json(json!([{
        "number": "F-2026-00001",
        "status_code": 210,
        "status_label": "Refusée",
        "status_comment": "Le taux de TVA de l'atelier est faux.",
    }]));

    // A second sync reads nothing twice.
    let _again = client::fake().with(
        "api.pa.test/flow-service/v1/flows/search",
        client::sequence()
            .push(json!({ "results": [flow("in-1", "SupplierInvoice")] }))
            .push(json!({ "results": [flow("st-1", "CustomerInvoiceLC")] })),
    );
    app.post("/api/platform/sync")
        .await
        .assert_json(json!({ "invoices": 0, "statuses": 0 }));
}

fn flow(id: &str, flow_type: &str) -> Value {
    json!({
        "flowId": id, "flowType": flow_type, "flowDirection": "In",
        "updatedAt": "2026-12-05T09:00:00Z", "acknowledgement": { "status": "Ok" }
    })
}
