use laravel::model::model;
use laravel::time::Timestamp;

/// An invoice issued for an order: its number, where its PDF is archived, and what the
/// plateforme agréée says of it.
#[model]
pub struct Invoice {
    pub id: i64,
    pub order_id: i64,
    pub number: String,
    pub issued_on: String,
    pub total_cents: i64,
    pub archive_path: String,
    pub flow_id: Option<String>,
    /// The last life-cycle status: 200 Déposée, 210 Refusée, 212 Encaissée, 213 Rejetée…
    pub status_code: Option<i64>,
    pub status_label: Option<String>,
    /// Why it was refused or rejected, as the buyer or the platform wrote it.
    pub status_comment: Option<String>,
    pub paid_on: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
