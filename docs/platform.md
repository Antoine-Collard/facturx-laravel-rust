# Plateforme agréée

Only a *plateforme agréée* (PA, formerly *plateforme de dématérialisation partenaire*, PDP)
transmits invoices to the administration and to the buyer's platform. The package talks to yours
through the standard API of AFNOR XP Z12-013, June 2026 edition: its OpenAPI annexes A (Flow
Service) and B (Directory Service) are version 1.3.0, as the FNFE-MPE publishes them. Clients
written for the earlier 1.2.0 annexes differ: 1.3.0 pages searches with a cursor and changed the
directory routes. Your platform gives you its URLs and credentials; the package creates no account.

A platform that offers only its own API is out of reach of this client. Ask yours whether it
implements XP Z12-013: no rule obliges it to.

## Tested on a real platform

On 3 December 2026 the client ran against the sandbox of SUPER PDP, a plateforme agréée
registered by the DGFiP, through its XP Z12-013 API (Flow Service 1.3.0):

- an OAuth2 token from client credentials, then an invoice sent as CII and accepted;
- the invoice found again by its tracking id, received by the buyer, downloaded and read back;
- the buyer's 210 « Refusée » and the seller's 212 « Encaissée » accepted, and the seller
  receiving the whole life cycle: 200 Déposée, 201 Émise, 202 Reçue, 203 Mise à disposition,
  210 Refusée with its reason and comment;
- the directory lines of a real company.

What it taught:

- When the platform refuses a flow, the acknowledgement may say only `Error`. The reason comes
  as a life-cycle status, 213 « Rejetée », with the rule broken (`BR-FR-21_BT-49`, for example):
  search the statuses received (`FlowQuery::received_statuses`) and download it.
- The platform applies the official French rules to what it receives: issue invoices with this
  package's checks on, and they pass.
- The tracking id is the sender's own: the buyer sees the flow without it.

Every platform implements the norm its own way and at its own pace: run the client on your
platform's test environment before production.

## Configure

```dotenv
FACTURX_PLATFORM_FLOW_URL=https://api.flow.example-pa.fr/flow-service
FACTURX_PLATFORM_DIRECTORY_URL=https://api.directory.example-pa.fr/directory-service
# A token the platform issued…
FACTURX_PLATFORM_TOKEN=…
# …or the OAuth2 client it gave you (client credentials): the token is requested, kept and
# renewed a minute before it expires.
FACTURX_PLATFORM_TOKEN_URL=https://auth.example-pa.fr/oauth/token
FACTURX_PLATFORM_CLIENT_ID=…
FACTURX_PLATFORM_CLIENT_SECRET=…
# When an accountant or a software publisher holds the account for several companies.
FACTURX_PLATFORM_ORGANIZATION_ID=…
```

The service provider registers `Platform` in the container, built on first injection:

```rust
use facturx_laravel_rust::platform::{Document, Platform};
use laravel::container::Inject;

pub async fn send(platform: Inject<Platform>, facturx: Inject<FacturX>) -> laravel::Result<String> {
    let pdf = facturx.pdf(&invoice).await?;
    let sent = platform.send(&Document::invoice(&pdf)).await?;
    Ok(sent.flow_id) // keep it with the invoice
}
```

Outside an application: `Platform::new(flow_url, Credentials::Token(..))`,
`.with_directory(url)`, `.for_organization(id)`, or `FacturXConfig::platform()`.

## Send

`Document::invoice(&pdf)` sends a Factur-X PDF rendered by the package, named after its number,
with that number as tracking id. `Document::new(name, bytes)` sends any file and reads its syntax
from its content: a PDF is `Factur-X`, a `CrossIndustryInvoice` is `CII`, an `Invoice` or
`CreditNote` is `UBL`, a CDAR status is `CDAR`, an e-reporting `Report` is `FRR`; anything else
is refused before sending (`FX-PLATFORM-SYNTAX`).

```rust
let document = Document::new("F-2026-00042.pdf", bytes)?
    .processing_rule(ProcessingRule::B2B) // otherwise the platform decides
    .tracking_id("F-2026-00042");          // your reference, to search by
let sent = platform.send(&document).await?;
```

The request is the norm's: `POST /v1/flows`, multipart, a `flowInfo` part (name, syntax, the
SHA-256 of the file, the processing rule and tracking id when given) and the `file` part. The
platform answers at once with a flow id; its checks come later.

## Follow the acknowledgement

```rust
let flow = platform.flow(&flow_id).await?;
if flow.is_refused() {
    for detail in &flow.acknowledgement.details {
        // reason_code: InvalidSchema, VirusFound, AlreadyExistingFlow…
    }
}
```

The acknowledgement is the platform's technical check: `Pending`, `Ok` or `Error`. A business
refusal of an invoice by its buyer comes as a life-cycle status instead (see `statuses.md`).

## Collect what you receive

```rust
use facturx_laravel_rust::platform::{DocType, FlowQuery};

let invoices = platform
    .search(&FlowQuery::received_invoices().updated_after(last_seen))
    .await?;
for flow in invoices {
    let bytes = platform.download(&flow.flow_id, DocType::Original).await?;
    let inspection = FacturX::inspect(&bytes); // or OfficialRules::inspect
    // store it; remember flow.updated_at as the next last_seen
}
let statuses = platform.search(&FlowQuery::received_statuses()).await?;
```

`search` follows every page of the answer (100 flows each), up to 10,000 flows: beyond, it fails
with `FX-PLATFORM-SEARCH` rather than drop the rest, and `.updated_after(..)` narrows it.
`FlowQuery::tracking_id(id)` finds what you sent under a reference, `.acknowledged("Error")` only
the refused.

## The directory

```rust
let lines = platform.directory_lines("222222226", None).await?;
// lines[0].addressing_identifier: the address to invoice it at (BT-49)
// lines[0].platform_type: WK for a plateforme agréée
```

## Webhooks

`platform.subscribe(callback_url, &["SupplierInvoice", "CustomerInvoiceLC"])` asks the platform
to call your route when such flows change, and returns the subscription with its signing key;
`unsubscribe(id)` cancels it. The norm defines an `Afnor-Signature` header on the calls but not
how it is computed: the package does not check it. Treat a call as a hint, and read the flow with
`platform.flow(..)` before acting on it.

## Commands

- `laravel facturx:send <file>`: send a file, print its flow id.
- `laravel facturx:flow <id>`: print a flow and its acknowledgement.
- `laravel facturx:received [--since=2026-12-01T00:00:00Z] [--statuses]`: list what the platform
  received for you.

## Test

Fake the platform with Laravel's HTTP client fake; the requests are those of the norm:

```rust
let http = laravel::http::client::fake().with(
    "pa.example/flow-service/v1/flows",
    client::response().status(202).json(json!({ "flowId": "7d4b0e1c", "submittedAt": "2026-12-03T10:15:30Z" })),
);
```

`tests/platform.rs` in the package shows sending, paging, OAuth2 tokens, downloads, the directory
and the platform's errors.

## Errors

`FX-PLATFORM-CONFIG`, `FX-PLATFORM-AUTH`, `FX-PLATFORM` (with the platform's `errorCode`),
`FX-PLATFORM-SYNTAX`: see `errors.md`.
