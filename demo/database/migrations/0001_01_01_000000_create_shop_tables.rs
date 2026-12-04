use laravel::db::AnyTransaction;

/// The shop: customers, their orders and order lines, the invoices issued for them, and what
/// the plateforme agréée delivered. The invoice numbers' table comes from the package's own
/// migration.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("customers", |table| {
            table.id();
            table.string("name");
            // A French business has a SIREN; a private person has none.
            table.string("siren").nullable();
            table.string("vat_number").nullable();
            table.string("email").nullable();
            table.string("street");
            table.string("post_code");
            table.string("city");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("orders", |table| {
            table.id();
            table.foreign_id("customer_id").constrained();
            table.string("reference").unique();
            // goods, services or mixed: the nature an invoice must state.
            table.string("nature");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("order_lines", |table| {
            table.id();
            table.foreign_id("order_id").constrained().cascade_on_delete();
            table.string("description");
            table.integer("quantity");
            // Amounts in cents and rates in basis points: exact on every database.
            table.integer("unit_price_cents");
            table.integer("vat_rate_basis_points");
        })
        .await?;

    tx.schema()
        .create("invoices", |table| {
            table.id();
            // One invoice per order: `billing::issue` returns the invoice already issued.
            table.foreign_id("order_id").constrained();
            table.string("number").unique();
            table.string("issued_on");
            table.integer("total_cents");
            // Where the issued PDF is archived, on FACTURX_DISK.
            table.string("archive_path");
            // The platform's flow, once sent, and the last life-cycle status it delivered.
            table.string("flow_id").nullable();
            table.integer("status_code").nullable();
            table.string("status_label").nullable();
            table.text("status_comment").nullable();
            table.string("paid_on").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("received_invoices", |table| {
            table.id();
            table.string("flow_id").unique();
            table.string("number");
            table.string("seller");
            table.boolean("acceptable");
            // What EN 16931 and the French rules found, when the invoice is not acceptable.
            table.text("findings").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("received_statuses", |table| {
            table.id();
            table.string("flow_id").unique();
            table.string("invoice_number").index();
            table.integer("code");
            table.timestamps();
        })
        .await
}
