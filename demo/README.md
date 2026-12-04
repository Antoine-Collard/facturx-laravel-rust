# A Laravel Rust shop that invoices with facturx-laravel-rust

A small API, on SQLite, that does what a French business owes for its invoices from September
2026. It does not cover the catalogue, the cart or the payment.

1. **Issue the invoice of an order, once.**
   - It takes a gap-free number, in the same transaction as the invoice row.
   - It renders the Factur-X PDF (EN 16931) and archives it in `factures/<year>/`.
2. **Send it to the plateforme agréée** (AFNOR XP Z12-013), when the customer is a French business.
   A sale to a private person goes to e-reporting.
3. **Declare it « Encaissée » (212)** once it is paid, for services whose VAT is due on payment.
4. **Bring back what the platform received.**
   - It checks supplier invoices against EN 16931 and the French rules.
   - It reads the life-cycle statuses of the shop's invoices, such as « Refusée » by the buyer with
     their reason, or « Rejetée » by a platform.

The billing is in [src/billing.rs](src/billing.rs), as plain functions. The handlers in
[src/http/handlers](src/http/handlers) only call them.

## Run it

You need Rust 1.99 or later. Nothing else: SQLite comes with the application.

```shell
cp .env.example .env
cargo run -- key:generate
cargo run -- migrate:fresh --seed   # two customers and their orders
cargo run                           # serves on http://127.0.0.1:8000
```

Then:

```shell
curl -X POST localhost:8000/api/orders/1/invoice -H 'Accept: application/json'
# {"number":"F-2026-00001","total_cents":258000,"archive_path":"factures/2026/F-2026-00001.pdf",...}

curl localhost:8000/api/invoices/F-2026-00001/pdf -o F-2026-00001.pdf

curl -X POST localhost:8000/api/invoices/F-2026-00001/payments \
  -H 'Accept: application/json' -H 'Content-Type: application/json' -d '{"paid_on":"2026-12-10"}'
```

| Route | What it does |
|---|---|
| `GET /api/orders` | The orders |
| `POST /api/orders/{order}/invoice` | Issues, archives and sends the order's invoice. Asking again returns the same invoice. An invoice the French rules refuse answers 422 with what to fix, and its number is given back. |
| `GET /api/invoices` | The invoices, with the last status the platform delivered |
| `GET /api/invoices/{number}/pdf` | The archived PDF, as issued |
| `POST /api/invoices/{number}/send` | Sends an invoice the platform did not take, for example when it was down |
| `POST /api/invoices/{number}/payments` | Records the payment, and sends « Encaissée » for services |
| `POST /api/platform/sync` | Brings back supplier invoices and statuses |
| `GET /api/received-invoices` | The supplier invoices, with what the checks found |

## Connect a plateforme agréée

Without `FACTURX_PLATFORM_*` in `.env`, invoices are issued and archived but not sent, and
`/api/platform/sync` answers 503 with the variable to set. Uncomment the block at the end of
`.env.example` and fill in what your platform gave you. The package's
[docs/platform.md](../docs/platform.md) explains each variable.

## Tests

```shell
cargo test
```

The tests fake the platform with Laravel's HTTP fake, and the disk with `storage::fake`. They cover:

- an invoice issued, archived and sent as the norm says;
- a sale to a private person that is not sent;
- a refused invoice whose number is given back;
- the « Encaissée » status with its amount;
- a sync that records a « Refusée » status with the buyer's reason, and reads nothing twice.

## In your own application

Replace the path dependency in `Cargo.toml` with the published crate:

```toml
facturx-laravel-rust = { version = "0.5", features = ["database"] }
```

Then register `FacturXServiceProvider` as [src/app.rs](src/app.rs) does.
