# Life-cycle statuses

Once an invoice is sent, its seller and its buyer say what becomes of it through their
platforms, as CDAR messages (flux 6). Two of them also go to the administration:

| Code | Status | Set by | To the administration |
|---|---|---|---|
| 204 | Prise en charge | buyer | no |
| 205 | Approuvée | buyer | no |
| 206 | Approuvée partiellement | buyer, with a reason | no |
| 207 | En litige | buyer, with a reason | no |
| 208 | Suspendue | buyer, with a reason | no |
| 209 | Complétée | seller | no |
| **210** | **Refusée** | buyer, with a reason and a comment | **yes** |
| 211 | Paiement transmis | buyer | no |
| **212** | **Encaissée** | seller, with the amount per rate | **yes** |

200 Déposée and 213 Rejetée are the platforms'. Every message the package writes passes the
FNFE-MPE rule set `fr-ctc-cdar` 1.4.0.04, which checks the D22B XSD too; CI checks those of
`examples/reporting.rs`.

## Collected (212)

A seller of services whose VAT is due on payment (no `FACTURX_VAT_ON_DEBITS`) owes it once paid.
A seller of goods, or of services under VAT on debits, owes none: its VAT is due when the goods
are delivered or the invoice issued, and the administration already knows it from the invoice.

```rust
use facturx_laravel_rust::status::Status;

let prepared = facturx.prepare(&invoice)?;
let status = Status::collected(prepared.invoice(), paid_on)?.platform("0042");
platform.send(&Document::new("212.xml", status.xml()?)?).await?;
```

It carries the amount collected at each rate, VAT included, in euros. A part payment, or a
refund (negative), gives the amounts:

```rust
Status::collected_amounts(prepared.invoice(), paid_on, &[(dec!(20), dec!(600))])?
```

Each payment is its own status.

## Refused (210), and the buyer's other answers

```rust
Status::refused(received, today, "TX_TVA_ERR", "Le livre est à 5,5 %, pas à 20 %.")
Status::approved(received, today)
Status::disputed(received, today, "QTE_ERR", "Deux jours, pas trois.")
Status::suspended(received, today, "JUSTIF_ABS", "Joignez le bon de commande.")
```

`received` is the invoice as `FacturX::inspect` read it. The reason must be one of the status's
list (FNFE-MPE, CL-09), the comment is mandatory:

- 210: `TX_TVA_ERR`, `MONTANTTOTAL_ERR`, `CALCUL_ERR`, `NON_CONFORME`, `DOUBLON`, `DEST_ERR`,
  `TRANSAC_INC`, `EMMET_INC`, `CONTRAT_TERM`, `DOUBLE_FACT`, `CMD_ERR`, `ADR_ERR`,
  `REF_CT_ABSENT`;
- 206, 207, 208: lists of their own (`QTE_ERR`, `PU_ERR`, `LIVR_INCOMP`, `JUSTIF_ABS`…); a reason
  outside its list is refused with `FX-STATUS-REASON`, whose message gives the list.

After a refusal, the seller cancels the invoice in its books with a credit note it does not send.

## The message

- It goes from the party that sets the status to the other, at the electronic address the
  invoice gives it (BT-34 or BT-49): the invoice as issued carries both.
- `.platform(id)`: the sending platform's registration number, `FACTURX_PLATFORM_ID`.
- `.received_on(date)`: when the invoice was received; the day it was issued by default.
- `.id(..)` and `.created_at(date, seconds)`: the message's id and time; by default
  `CDV-<code>-<number>-<time>` and now.
- `is_mandatory()`: 210 and 212, which the platform transmits within 24 hours.

## Receive

Statuses about your invoices come back through the platform: search them, download each, and
read it with `Received::read`:

```rust
use facturx_laravel_rust::status::Received;

for flow in platform.search(&FlowQuery::received_statuses().updated_after(last_seen)).await? {
    let bytes = platform.download(&flow.flow_id, DocType::Original).await?;
    let status = Received::read(&bytes)?;
    // status.invoice_number, status.code (210, 212, 213…), status.reason_code, status.comment
    if status.is_rejection() {
        // 213 Rejetée by a platform: the comment names the rule broken, such as BR-FR-21_BT-49
    }
}
```

A refused or rejected invoice is cancelled in your books with a credit note you do not send.

## Errors

`FX-STATUS-PLATFORM`, `FX-STATUS-PARTY`, `FX-STATUS-ADDRESS`, `FX-STATUS-REASON`,
`FX-STATUS-AMOUNT`, `FX-STATUS-READ`: see `errors.md`.
