use laravel::Application;
use laravel::foundation::ApplicationBuilder;

use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        // Registers FacturX, its configuration (FACTURX_* in .env), the plateforme agréée, the
        // `facturx:*` commands and the table of invoice numbers.
        .with_providers(|providers| {
            providers.add(facturx_laravel_rust::FacturXServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.api(routes::api::routes).health("/up");
        })
}

pub fn create() -> Application {
    configure().create()
}
