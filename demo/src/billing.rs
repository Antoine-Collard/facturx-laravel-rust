//! The billing of the shop: issue the invoice of an order, send it to the plateforme agréée,
//! declare it collected, and bring back what the platform received.
//!
//! Plain functions, as Laravel recommends for stateless domain logic: the handlers call them,
//! and so could a queued job or a command.

use facturx_laravel_rust::platform::{DocType, Document, FlowQuery, Platform};
use facturx_laravel_rust::status::{Received, Status};
use facturx_laravel_rust::{Date, Decimal, FacturX, FacturXConfig, Kind, Nature};
use laravel::db;
use laravel::model::{create, update};

use crate::models::{Customer, Invoice, Order, OrderLine, ReceivedInvoice, ReceivedStatus};

/// Issues the invoice of `order`, once: a gap-free number, the Factur-X PDF archived for ten
/// years, then sent to the platform when one is configured.
///
/// The number is taken in the transaction that records the invoice. An invoice the French rules
/// refuse rolls the transaction back and gives its number back: the series keeps no gap.
///
/// Once recorded, the invoice is issued, whatever the platform answers: a failed sending is
/// reported, the invoice comes back without its `flow_id`, and asking again tries again.
pub async fn issue(facturx: &FacturX, order: &Order) -> laravel::Result<Invoice> {
    if let Some(mut issued) = Invoice::query()
        .filter(Invoice::order_id.eq(order.id))
        .first()
        .await?
    {
        try_send(facturx, &mut issued).await;
        return Ok(issued);
    }
    let customer = Customer::find_or_fail(order.customer_id).await?;
    let lines = OrderLine::query()
        .filter(OrderLine::order_id.eq(order.id))
        .get()
        .await?;
    let today = facturx_laravel_rust::today();

    let mut invoice = db::transaction(async |_| {
        let number = facturx.next_number(Kind::Invoice, today).await?;
        let mut draft =
            facturx_laravel_rust::Invoice::new(&number, today, customer.to_invoice_customer())
                .nature(order.invoice_nature())
                .purchase_order(&order.reference);
        for line in &lines {
            draft = draft.line(line.to_invoice_line());
        }
        let pdf = facturx.pdf(&draft).await?;
        let path = facturx.archive(&pdf).await?;
        let total = facturx.prepare(&draft)?.invoice().totals.gross_total;

        create!(Invoice {
            order_id: order.id,
            number: &number,
            issued_on: today.to_string(),
            total_cents: cents(total.into_decimal()),
            archive_path: &path,
        })
        .await
    })
    .await?;

    try_send(facturx, &mut invoice).await;
    Ok(invoice)
}

/// Sends the invoice, and reports a failure without failing the caller.
async fn try_send(facturx: &FacturX, invoice: &mut Invoice) {
    if let Err(error) = send(facturx, invoice).await {
        laravel::report(error);
    }
}

/// Sends the archived invoice to the platform, when one is configured and it was not sent yet.
/// Its acknowledgement and statuses come back later, with [`sync`].
pub async fn send(facturx: &FacturX, invoice: &mut Invoice) -> laravel::Result<()> {
    if invoice.flow_id.is_some() {
        return Ok(());
    }
    // A sale to a private person is not e-invoiced: it goes to e-reporting (see the package's
    // docs/ereporting.md), summed with the other sales of its day.
    let order = Order::find_or_fail(invoice.order_id).await?;
    let customer = Customer::find_or_fail(order.customer_id).await?;
    if customer.siren.is_none() {
        return Ok(());
    }
    // Without FACTURX_PLATFORM_*, the invoice is issued and archived, and sent another way.
    let Ok(platform) = laravel::resolve::<Platform>().await else {
        return Ok(());
    };
    let pdf = archived(facturx, invoice).await?;
    let document =
        Document::new(format!("{}.pdf", invoice.number), pdf)?.tracking_id(&invoice.number);
    let sent = platform.send(&document).await?;
    update!(invoice {
        flow_id: sent.flow_id
    })
    .await?;
    Ok(())
}

/// Records that the invoice was paid on `paid_on`. A seller of services whose VAT is due on
/// payment then owes the platform the « Encaissée » status (212), with the amount per rate.
pub async fn collect(
    facturx: &FacturX,
    invoice: &mut Invoice,
    paid_on: Date,
) -> laravel::Result<()> {
    update!(invoice {
        paid_on: paid_on.to_string()
    })
    .await?;

    let order = Order::find_or_fail(invoice.order_id).await?;
    // Goods, or services under VAT on debits: the VAT was due on delivery or invoicing, and no
    // status is owed. A mixed sale would declare only its services: this shop keeps it simple.
    if order.invoice_nature() != Nature::Services || facturx.settings().vat_on_debits {
        return Ok(());
    }
    let Ok(platform) = laravel::resolve::<Platform>().await else {
        return Ok(());
    };
    // The status is built from the invoice as issued: the archived PDF carries its XML.
    let pdf = archived(facturx, invoice).await?;
    let inspection = FacturX::inspect(&pdf);
    let Some(issued) = inspection.invoice() else {
        return Err(laravel::Error::msg(format!(
            "The archived invoice {} cannot be read back: {inspection}",
            invoice.number
        )));
    };
    let platform_id = laravel::config()
        .section::<FacturXConfig>()
        .platform_id
        .clone()
        .unwrap_or_default();
    let status = Status::collected(issued, paid_on)?
        .platform(platform_id)
        .xml()?;
    platform
        .send(&Document::new(
            format!("{}-212.xml", invoice.number),
            status,
        )?)
        .await?;
    Ok(())
}

/// What a [`sync`] brought back.
#[derive(Debug, Default, serde::Serialize)]
pub struct Synced {
    pub invoices: usize,
    pub statuses: usize,
}

/// Brings back what the platform received since the last sync: invoices from suppliers, checked
/// against EN 16931 and the French rules, and the life-cycle statuses of the invoices this shop
/// sent (« Refusée » by the buyer, « Rejetée » by a platform, and the others).
pub async fn sync(platform: &Platform) -> laravel::Result<Synced> {
    let mut synced = Synced::default();

    for flow in platform.search(&FlowQuery::received_invoices()).await? {
        if ReceivedInvoice::query()
            .filter(ReceivedInvoice::flow_id.eq(&flow.flow_id))
            .first()
            .await?
            .is_some()
        {
            continue;
        }
        let bytes = platform.download(&flow.flow_id, DocType::Original).await?;
        let inspection = FacturX::inspect(&bytes);
        let (number, seller) = inspection.invoice().map_or_else(Default::default, |read| {
            (
                read.number.clone().unwrap_or_default(),
                read.seller.name.clone().unwrap_or_default(),
            )
        });
        let acceptable = inspection.is_acceptable();
        create!(ReceivedInvoice {
            flow_id: &flow.flow_id,
            number,
            seller,
            acceptable,
            findings: (!acceptable).then(|| inspection.to_string()),
        })
        .await?;
        synced.invoices += 1;
    }

    let mut statuses = platform.search(&FlowQuery::received_statuses()).await?;
    // Oldest first, so the invoice ends with its latest status.
    statuses.sort_by(|a, b| a.updated_at.cmp(&b.updated_at));
    for flow in statuses {
        if ReceivedStatus::query()
            .filter(ReceivedStatus::flow_id.eq(&flow.flow_id))
            .first()
            .await?
            .is_some()
        {
            continue;
        }
        let bytes = platform.download(&flow.flow_id, DocType::Original).await?;
        let status = Received::read(&bytes)?;
        create!(ReceivedStatus {
            flow_id: &flow.flow_id,
            invoice_number: &status.invoice_number,
            code: i64::from(status.code),
        })
        .await?;
        if let Some(mut invoice) = Invoice::query()
            .filter(Invoice::number.eq(&status.invoice_number))
            .first()
            .await?
        {
            update!(invoice {
                status_code: i64::from(status.code),
                status_label: status.label.clone(),
                status_comment: status.comment.clone(),
            })
            .await?;
        }
        synced.statuses += 1;
    }
    Ok(synced)
}

/// The archived PDF of an invoice: the legal copy, never rendered again.
pub async fn archived(facturx: &FacturX, invoice: &Invoice) -> laravel::Result<Vec<u8>> {
    let disk = laravel::storage::disk(&facturx.settings().archive_disk)?;
    Ok(disk.get(&invoice.archive_path).await?.to_vec())
}

/// 1 620.00 is 162 000 cents.
fn cents(amount: Decimal) -> i64 {
    let mut amount = amount.round_dp(2);
    amount.rescale(2);
    i64::try_from(amount.mantissa()).unwrap_or(i64::MAX)
}
