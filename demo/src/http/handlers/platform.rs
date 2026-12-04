use facturx_laravel_rust::platform::Platform;
use laravel::prelude::*;

use crate::billing::{self, Synced};
use crate::models::ReceivedInvoice;

/// `POST /api/platform/sync`: brings back the supplier invoices and the life-cycle statuses the
/// platform received. A scheduled task could call `billing::sync` every few minutes instead.
///
/// Without `FACTURX_PLATFORM_*` in `.env`, answers 503 with what to set.
pub async fn sync() -> laravel::Result<Json<Synced>> {
    let platform = match laravel::resolve::<Platform>().await {
        Ok(platform) => platform,
        Err(error) => {
            let cause = error.chain().last().map(ToString::to_string);
            laravel::abort!(503, "{}", cause.unwrap_or_else(|| error.to_string()))
        }
    };
    Ok(Json(billing::sync(&platform).await?))
}

/// `GET /api/received-invoices`: the supplier invoices, with what the checks found.
pub async fn received() -> laravel::Result<Json<Vec<ReceivedInvoice>>> {
    Ok(Json(
        ReceivedInvoice::query()
            .order_by(ReceivedInvoice::id.desc())
            .get()
            .await?,
    ))
}
