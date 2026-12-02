use laravel::db::AnyTransaction;

/// One row per numbering series (`F-2026`, `A-2026`…), holding the last number given out.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE facturx_sequences (series VARCHAR(64) PRIMARY KEY, last_number BIGINT NOT NULL)",
    )
    .statement()
    .await?;
    Ok(())
}
