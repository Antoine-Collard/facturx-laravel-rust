use laravel::model::model;
use laravel::time::Timestamp;

/// An invoice a supplier sent, as the platform delivered it and the package checked it.
#[model]
pub struct ReceivedInvoice {
    pub id: i64,
    pub flow_id: String,
    pub number: String,
    pub seller: String,
    pub acceptable: bool,
    pub findings: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A life-cycle status the platform delivered, kept so it is read once.
#[model]
pub struct ReceivedStatus {
    pub id: i64,
    pub flow_id: String,
    pub invoice_number: String,
    pub code: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
