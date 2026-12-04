use laravel::prelude::*;

use crate::http::handlers::{invoices, orders, platform};

pub fn routes(route: &mut Router) {
    route.get("/orders", orders::index);
    route.post("/orders/{order}/invoice", orders::invoice);

    route.get("/invoices", invoices::index);
    route.get("/invoices/{invoice:number}/pdf", invoices::pdf);
    route.post("/invoices/{invoice:number}/send", invoices::send);
    route.post("/invoices/{invoice:number}/payments", invoices::paid);

    route.post("/platform/sync", platform::sync);
    route.get("/received-invoices", platform::received);

    route.fallback(async || laravel::abort(404));
}
