use facturx_laravel_rust::{Date, FacturX};
use laravel::container::Inject;
use laravel::http::{IntoResponse, Response, header};
use laravel::prelude::*;

use crate::billing;
use crate::models::Invoice;

/// `GET /api/invoices`: every invoice, with the last status the platform delivered.
pub async fn index() -> laravel::Result<Json<Vec<Invoice>>> {
    Ok(Json(
        Invoice::query().order_by(Invoice::id.desc()).get().await?,
    ))
}

/// `GET /api/invoices/{number}/pdf`: the archived Factur-X PDF, as issued.
pub async fn pdf(invoice: Invoice, facturx: Inject<FacturX>) -> laravel::Result<Response> {
    let pdf = billing::archived(&facturx, &invoice).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"{}.pdf\"", invoice.number),
            ),
        ],
        pdf,
    )
        .into_response())
}

/// `POST /api/invoices/{number}/send`: sends an invoice the platform did not take yet, such as
/// when it was down.
pub async fn send(
    mut invoice: Invoice,
    facturx: Inject<FacturX>,
) -> laravel::Result<Json<Invoice>> {
    billing::send(&facturx, &mut invoice).await?;
    Ok(Json(invoice))
}

#[laravel::input]
#[validate(anyone)]
pub struct Payment {
    /// `2026-12-10`; today when absent.
    #[validate(date)]
    pub paid_on: Option<String>,
}

/// `POST /api/invoices/{number}/payments`: the invoice was paid. For services, the platform is
/// told « Encaissée » (212).
pub async fn paid(
    mut invoice: Invoice,
    facturx: Inject<FacturX>,
    Valid(payment): Valid<Payment>,
) -> laravel::Result<Json<Invoice>> {
    let paid_on = match payment.paid_on.as_deref() {
        Some(date) => Date::parse(date)
            .map_err(|e| laravel::Error::msg(format!("paid_on « {date} » : {e}")))?,
        None => facturx_laravel_rust::today(),
    };
    billing::collect(&facturx, &mut invoice, paid_on).await?;
    Ok(Json(invoice))
}
