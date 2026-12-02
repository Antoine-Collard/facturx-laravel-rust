//! Invoice numbers without gaps, one series per kind of document and per year.
//!
//! French law wants invoice numbers unique and in an unbroken chronological sequence. The last
//! number of each series is kept in the `facturx_sequences` table and taken under a row lock, so
//! two requests never get the same number. Call it inside the transaction that saves the invoice:
//! if that transaction rolls back, so does the number, and the sequence keeps no hole.

use std::sync::atomic::{AtomicBool, Ordering};

use en16931::Date;
use laravel::db::{self, col, values};

use crate::model::Kind;
use crate::service::FacturX;

impl FacturX {
    /// The next number of a kind of document, in the series of the year: `F-2026-00042`.
    ///
    /// Numbers come from the `facturx_sequences` table without gaps: call it inside the
    /// transaction that saves the invoice, so that a rollback gives the number back. On a
    /// [fake](FacturX::fake) the database is not touched: the numbers are counted in memory.
    ///
    /// ```ignore
    /// let number = db::transaction(async |_| {
    ///     let number = facturx.next_number(Kind::Invoice, date).await?;
    ///     db::table("invoices").insert(values! { number: number.clone(), order_id: 7 }).await?;
    ///     Ok(number)
    /// })
    /// .await?;
    /// ```
    ///
    /// # Errors
    ///
    /// When the database fails, or the migration has not run.
    pub async fn next_number(&self, kind: Kind, date: Date) -> laravel::Result<String> {
        let series = format!("{}-{}", self.settings().prefixes.of(kind), date.year());
        let number = match self.fake_next(&series) {
            Some(number) => number,
            None => next(&series).await.map_err(|e| {
                laravel::Error::msg(format!(
                    "[FX-NUMBERING] Le numéro de la série « {series} » n'a pas pu être pris : {e}. Si la table facturx_sequences n'existe pas, lancez « laravel migrate »."
                ))
            })?,
        };
        Ok(format!("{series}-{number:05}"))
    }
}

/// The table holding the last number of each series.
const TABLE: &str = "facturx_sequences";

/// How many times the first number of a new series is tried, when two requests create it at once.
const ATTEMPTS: usize = 3;

/// The next number of `series`, starting at 1.
///
/// Only the creation of the series' row can lose a race, so only a failed insert is retried: the
/// next attempt finds the row the other request created and locks it.
pub(crate) async fn next(series: &str) -> laravel::Result<i64> {
    let mut attempt = 1;
    loop {
        let insert_failed = AtomicBool::new(false);
        let taken = db::transaction(async |_| take(series, &insert_failed).await).await;
        if taken.is_err() && insert_failed.load(Ordering::Relaxed) && attempt < ATTEMPTS {
            attempt += 1;
        } else {
            return taken;
        }
    }
}

/// Locks the row of `series` and counts up, or creates the row.
async fn take(series: &str, insert_failed: &AtomicBool) -> laravel::Result<i64> {
    let series = series.to_owned();
    let last: Option<i64> = db::table(TABLE)
        .filter(col("series").eq(series.clone()))
        .lock_for_update()
        .value("last_number")
        .await?;
    if let Some(last) = last {
        db::table(TABLE)
            .filter(col("series").eq(series))
            .update(values! { last_number: last + 1 })
            .await?;
        Ok(last + 1)
    } else {
        db::table(TABLE)
            .insert(values! { series: series, last_number: 1_i64 })
            .await
            .inspect_err(|_| insert_failed.store(true, Ordering::Relaxed))?;
        Ok(1)
    }
}
