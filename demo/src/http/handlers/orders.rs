use facturx_laravel_rust::FacturX;
use laravel::container::Inject;
use laravel::prelude::*;

use crate::billing;
use crate::models::{Invoice, Order};

/// `GET /api/orders`
pub async fn index() -> laravel::Result<Json<Vec<Order>>> {
    Ok(Json(Order::query().order_by(Order::id.asc()).get().await?))
}

/// `POST /api/orders/{order}/invoice`: issues the order's invoice, archives it, and sends it to
/// the plateforme agréée. Calling it again returns the same invoice.
///
/// An order the French rules refuse answers 422, with the code of each finding and what to fix.
pub async fn invoice(order: Order, facturx: Inject<FacturX>) -> laravel::Result<Json<Invoice>> {
    Ok(Json(billing::issue(&facturx, &order).await?))
}
