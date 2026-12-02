//! Invoice numbers without gaps, one series per prefix and per year: a credit note on a deposit
//! shares the credit notes' series.
//!
//! French law wants invoice numbers unique and in an unbroken chronological sequence. The last
//! number of each series is kept in the `facturx_sequences` table and taken under a row lock, so
//! two requests never get the same number. Call it inside the transaction that saves the invoice:
//! if that transaction rolls back, so does the number, and the sequence keeps no hole.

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
        let prefix = self.settings().prefixes.of(kind);
        // A number the French rules would refuse must not be spent.
        if !crate::provider::is_valid_prefix(prefix) {
            return Err(laravel::Error::msg(format!(
                "[FX-PREFIX] Le préfixe « {prefix} » ne peut pas commencer un numéro de facture : {} caractères au plus, faits de lettres, chiffres et + - _ / (ni espace ni point). Corrigez Settings.prefixes.",
                crate::provider::MAX_PREFIX_LENGTH
            )));
        }
        let series = format!("{prefix}-{}", date.year());
        let number = match self.fake_next(&series) {
            Some(number) => number,
            None => next(&series).await.map_err(|e| {
                // A MariaDB server reached through a mysql:// URL is sent MySQL 8 syntax it rejects.
                let error = e.to_string();
                let mariadb = if error.contains("MariaDB") && error.contains("SQL syntax") {
                    " Le serveur est MariaDB : déclarez-le comme tel, DATABASE_URL=mariadb://… au lieu de mysql://…, pour que les requêtes lui soient écrites dans sa syntaxe."
                } else {
                    ""
                };
                laravel::Error::msg(format!(
                    "[FX-NUMBERING] Le numéro de la série « {series} » n'a pas pu être pris : {e}. Si la table facturx_sequences n'existe pas, lancez « laravel migrate ».{mariadb}"
                ))
            })?,
        };
        Ok(format!("{series}-{number:05}"))
    }
}

/// The table holding the last number of each series.
const TABLE: &str = "facturx_sequences";

/// The next number of `series`, starting at 1.
///
/// One statement creates the series' row or counts up on it, and takes the row's exclusive lock
/// as it writes: nothing is read before the lock. Two requests that start a new series at once
/// therefore queue on the row instead of each locking the gap where it would go, which deadlocks
/// on MySQL, and neither sees the other's number. The number is then read back under that lock.
pub(crate) async fn next(series: &str) -> laravel::Result<i64> {
    db::transaction(async |_| {
        db::table(TABLE)
            .upsert(
                values! { series: series.to_owned(), last_number: 1_i64 },
                ["series"],
                values! { last_number: col(format!("{TABLE}.last_number")) + 1_i64 },
            )
            .await?;
        let last: Option<i64> = db::table(TABLE)
            .filter(col("series").eq(series.to_owned()))
            .value("last_number")
            .await?;
        last.ok_or_else(|| laravel::Error::msg("the series row was not written"))
    })
    .await
}
