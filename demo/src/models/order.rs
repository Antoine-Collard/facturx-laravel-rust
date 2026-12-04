use facturx_laravel_rust::{Decimal, Line, Nature};
use laravel::model::model;
use laravel::time::Timestamp;

#[model]
pub struct Order {
    pub id: i64,
    pub customer_id: i64,
    pub reference: String,
    pub nature: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Order {
    /// What the order sells: an invoice must say whether it is goods, services or both.
    pub fn invoice_nature(&self) -> Nature {
        match self.nature.as_str() {
            "goods" => Nature::Goods,
            "mixed" => Nature::Mixed,
            _ => Nature::Services,
        }
    }
}

#[model]
pub struct OrderLine {
    pub id: i64,
    pub order_id: i64,
    pub description: String,
    pub quantity: i64,
    pub unit_price_cents: i64,
    pub vat_rate_basis_points: i64,
}

impl OrderLine {
    /// The line of the invoice: 1250 cents is 12.50, 550 basis points is 5.5 %.
    pub fn to_invoice_line(&self) -> Line {
        Line::new(
            &self.description,
            Decimal::from(self.quantity),
            Decimal::new(self.unit_price_cents, 2),
            Decimal::new(self.vat_rate_basis_points, 2),
        )
    }
}
