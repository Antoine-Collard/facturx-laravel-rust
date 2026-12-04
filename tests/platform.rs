//! The client of the *plateforme agréée* (AFNOR XP Z12-013) against a platform faked from the
//! norm's `OpenAPI` annexes: requests as the norm defines them, answers in its schemas.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use facturx_laravel_rust::platform::{
    Credentials, DocType, Document, FlowQuery, Platform, ProcessingRule, Syntax,
};
use laravel::http::Method;
use laravel::http::client::{self, Request};
use laravel::testing::prelude::Application;
use serde_json::{Value, json};

const FLOW: &str = "https://api.flow.pa.example/flow-service";
const DIRECTORY: &str = "https://api.directory.pa.example/directory-service";

fn create() -> Application {
    Application::configure().for_testing("").create()
}

fn platform() -> Platform {
    Platform::new(FLOW, Credentials::Token("jwt-token".to_owned())).with_directory(DIRECTORY)
}

fn invoice_xml() -> Vec<u8> {
    common::facturx()
        .xml(&common::invoice())
        .unwrap()
        .into_bytes()
}

fn flow(id: &str, status: &str) -> Value {
    json!({
        "flowId": id, "name": format!("{id}.pdf"), "flowSyntax": "Factur-X",
        "flowProfile": "CIUS", "processingRule": "B2B", "processingRuleSource": "Computed",
        "flowType": "SupplierInvoice", "flowDirection": "In",
        "submittedAt": "2026-12-03T09:00:00Z", "updatedAt": "2026-12-03T09:00:05Z",
        "acknowledgement": { "status": status }
    })
}

#[laravel::test(app = create)]
async fn an_invoice_is_sent_as_a_multipart_flow_with_its_digest(_app: Application) {
    let http = client::fake().with(
        "pa.example/flow-service/v1/flows",
        client::response().status(202).json(json!({
            "flowId": "7d4b0e1c", "submittedAt": "2026-12-03T10:15:30Z",
            "name": "F-2026-00042.xml", "flowSyntax": "CII"
        })),
    );
    let document = Document::new("F-2026-00042.xml", invoice_xml())
        .unwrap()
        .processing_rule(ProcessingRule::B2B)
        .tracking_id("F-2026-00042");
    assert_eq!(document.syntax(), Syntax::Cii);

    let sent = platform().send(&document).await.unwrap();

    assert_eq!(sent.flow_id, "7d4b0e1c");
    http.assert_sent(|request: &Request| {
        let info = request.files().iter().find(|f| f.name() == "flowInfo");
        let file = request.files().iter().find(|f| f.name() == "file");
        let info: Value = info.map_or(Value::Null, |f| {
            serde_json::from_slice(f.contents()).unwrap()
        });
        request.method() == Method::POST
            && request.url() == format!("{FLOW}/v1/flows")
            && request.has_header("authorization", "Bearer jwt-token")
            && info["name"] == "F-2026-00042.xml"
            && info["flowSyntax"] == "CII"
            && info["processingRule"] == "B2B"
            && info["trackingId"] == "F-2026-00042"
            && info["sha256"].as_str().is_some_and(|h| h.len() == 64)
            && file.is_some_and(|f| {
                f.file_name() == "F-2026-00042.xml" && f.content_type() == "application/xml"
            })
    });
}

#[laravel::test(app = create)]
async fn client_credentials_get_a_token_once_and_keep_it(_app: Application) {
    let tokens = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&tokens);
    let http = client::fake()
        .with("pa.example/token", move |request: &Request| {
            counted.fetch_add(1, Ordering::SeqCst);
            assert_eq!(request.data()["grant_type"], "client_credentials");
            client::response().json(json!({
                "access_token": "issued", "token_type": "Bearer", "expires_in": 3600
            }))
        })
        .with("pa.example/flow-service/v1/flows/*", flow("a1", "Ok"));
    let platform = Platform::new(
        FLOW,
        Credentials::Client {
            token_url: "https://auth.pa.example/token".to_owned(),
            id: "app".to_owned(),
            secret: "secret".to_owned(),
        },
    );

    platform.flow("a1").await.unwrap();
    platform.flow("a1").await.unwrap();

    assert_eq!(tokens.load(Ordering::SeqCst), 1);
    http.assert_sent(|request: &Request| {
        request.url().contains("/v1/flows/a1")
            && request.has_header("authorization", "Bearer issued")
    });
}

#[laravel::test(app = create)]
async fn a_search_follows_every_cursor(_app: Application) {
    let http = client::fake().with(
        "pa.example/flow-service/v1/flows/search",
        client::sequence()
            .push(json!({ "limit": 100, "nextCursor": "page-2", "results": [flow("a1", "Ok")] }))
            .push(json!({ "limit": 100, "results": [flow("a2", "Ok")] })),
    );

    let flows = platform()
        .search(&FlowQuery::received_invoices().updated_after("2026-12-01T00:00:00Z"))
        .await
        .unwrap();

    let ids: Vec<&str> = flows.iter().map(|f| f.flow_id.as_str()).collect();
    assert_eq!(ids, ["a1", "a2"]);
    http.assert_sent(|request: &Request| {
        let body = request.data();
        body["where"]["flowDirection"] == json!(["In"])
            && body["where"]["flowType"] == json!(["SupplierInvoice"])
            && body["where"]["updatedAfter"] == "2026-12-01T00:00:00Z"
            && body["cursor"] == "page-2"
    });
}

#[laravel::test(app = create)]
async fn a_search_with_too_many_pages_fails_instead_of_dropping_flows(_app: Application) {
    // Every page has a next one: 100 pages of 100 flows are read, and more remain.
    let http = client::fake().with(
        "pa.example/flow-service/v1/flows/search",
        json!({ "limit": 100, "nextCursor": "next", "results": [flow("a1", "Ok")] }),
    );

    let error = platform()
        .search(&FlowQuery::received_invoices())
        .await
        .unwrap_err();

    assert_eq!(error.code(), "FX-PLATFORM-SEARCH");
    assert!(error.to_string().contains("10000"), "{error}");
    http.assert_sent_count(100);
}

#[laravel::test(app = create)]
async fn a_refused_flow_says_why(_app: Application) {
    let mut refused = flow("a3", "Error");
    refused["acknowledgement"]["details"] = json!([{
        "level": "Error", "item": "/rsm:CrossIndustryInvoice",
        "reasonCode": "InvalidSchema", "reasonMessage": "XML does not match the schema"
    }]);
    let _http = client::fake().with("pa.example/flow-service/v1/flows/a3*", refused);

    let flow = platform().flow("a3").await.unwrap();

    assert!(flow.is_refused());
    assert!(!flow.is_accepted());
    assert_eq!(flow.acknowledgement.details[0].reason_code, "InvalidSchema");
}

#[laravel::test(app = create)]
async fn a_received_file_is_downloaded(_app: Application) {
    let http = client::fake().with(
        "pa.example/flow-service/v1/flows/a1*",
        client::response()
            .header("content-type", "application/octet-stream")
            .body("%PDF-1.7 received"),
    );

    let bytes = platform().download("a1", DocType::Original).await.unwrap();

    assert_eq!(bytes, b"%PDF-1.7 received");
    http.assert_sent(|request: &Request| request.url().contains("docType=Original"));
}

#[laravel::test(app = create)]
async fn the_directory_is_searched_by_siren_and_siret(_app: Application) {
    let http = client::fake().with(
        "pa.example/directory-service/v1/directory-line/search",
        json!({
            "search": {}, "totalNumberOfResults": 1,
            "results": [{
                "addressingIdentifier": "222222226", "platformType": "WK",
                "directoryLineStatus": "Enabled", "siren": "222222226"
            }]
        }),
    );

    let lines = platform()
        .directory_lines("222222226", Some("22222222600019"))
        .await
        .unwrap();

    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].addressing_identifier, "222222226");
    assert_eq!(lines[0].platform_type, "WK");
    http.assert_sent(|request: &Request| {
        let body = request.data();
        body["filters"]["siren"] == json!({ "op": "strict", "value": "222222226" })
            && body["filters"]["siret"] == json!({ "op": "strict", "value": "22222222600019" })
    });
}

#[laravel::test(app = create)]
async fn refusals_carry_the_platforms_error_code(_app: Application) {
    let _http = client::fake()
        .with(
            "pa.example/flow-service/v1/flows/denied*",
            client::response()
                .status(401)
                .json(json!({ "errorCode": "MISSING_TOKEN" })),
        )
        .with(
            "pa.example/flow-service/v1/flows",
            client::response().status(422).json(json!({
                "errorCode": "UNPROCESSABLE_ENTITY", "errorMessage": "Entity consistency error"
            })),
        );

    let auth = platform().flow("denied").await.unwrap_err();
    assert_eq!(auth.code(), "FX-PLATFORM-AUTH");

    let document = Document::new("F.xml", invoice_xml()).unwrap();
    let refused = platform().send(&document).await.unwrap_err();
    assert_eq!(refused.code(), "FX-PLATFORM");
    assert!(
        refused.to_string().contains("UNPROCESSABLE_ENTITY"),
        "{refused}"
    );
}

#[laravel::test(app = create)]
async fn a_status_is_sent_as_not_applicable(_app: Application) {
    let http = client::fake().with(
        "pa.example/flow-service/v1/flows",
        client::response()
            .status(202)
            .json(json!({ "flowId": "c1", "submittedAt": "2026-12-03T10:15:30Z" })),
    );
    let status = b"<rsm:CrossDomainAcknowledgementAndResponse xmlns:rsm=\"x\"/>".to_vec();
    let document = Document::new("212.xml", status).unwrap();
    assert_eq!(document.syntax(), Syntax::Cdar);

    platform().send(&document).await.unwrap();

    http.assert_sent(|request: &Request| {
        let info = request.files().iter().find(|f| f.name() == "flowInfo");
        let info: Value = info.map_or(Value::Null, |f| {
            serde_json::from_slice(f.contents()).unwrap()
        });
        info["flowSyntax"] == "CDAR" && info["processingRule"] == "NotApplicable"
    });
}

#[test]
fn a_document_the_platform_cannot_take_is_refused_before_sending() {
    let error = Document::new("page.html", b"<html></html>".to_vec()).unwrap_err();
    assert_eq!(error.code(), "FX-PLATFORM-SYNTAX");
}

#[test]
fn the_directory_needs_its_url() {
    let without = Platform::new(FLOW, Credentials::Token("t".to_owned()));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let error = runtime
        .block_on(without.directory_lines("222222226", None))
        .unwrap_err();
    assert_eq!(error.code(), "FX-PLATFORM-CONFIG");
}
