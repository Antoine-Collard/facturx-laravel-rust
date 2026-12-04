use laravel::db::seeder;
use laravel::model::create;

use crate::models::{Customer, Order, OrderLine};

/// Two customers and their orders: a business in France, invoiced in the B2B flow, and a private
/// person. The identifiers are fictitious.
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    let globex = create!(Customer {
        name: "Globex SAS",
        siren: "222222226",
        vat_number: "FR46222222226",
        email: "compta@globex.example",
        street: "5 avenue des Tilleuls",
        post_code: "75011",
        city: "Paris",
    })
    .await?;
    let order = create!(Order {
        customer_id: globex.id,
        reference: "CMD-2026-0001",
        nature: "services",
    })
    .await?;
    create!(OrderLine {
        order_id: order.id,
        description: "Accompagnement stratégique",
        quantity: 3_i64,
        unit_price_cents: 45_000_i64,
        vat_rate_basis_points: 2_000_i64,
    })
    .await?;
    create!(OrderLine {
        order_id: order.id,
        description: "Atelier de cadrage",
        quantity: 1_i64,
        unit_price_cents: 80_000_i64,
        vat_rate_basis_points: 2_000_i64,
    })
    .await?;

    let jeanne = create!(Customer {
        name: "Jeanne Martin",
        email: "jeanne.martin@example.com",
        street: "3 place aux Herbes",
        post_code: "69003",
        city: "Lyon",
    })
    .await?;
    let order = create!(Order {
        customer_id: jeanne.id,
        reference: "CMD-2026-0002",
        nature: "goods",
    })
    .await?;
    create!(OrderLine {
        order_id: order.id,
        description: "Livre blanc imprimé",
        quantity: 2_i64,
        unit_price_cents: 2_500_i64,
        vat_rate_basis_points: 550_i64,
    })
    .await?;
    Ok(())
}
