use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// The seller every test invoices as (fictitious identifiers).
pub const SELLER: [(&str, &str); 10] = [
    ("FACTURX_SELLER_NAME", "Atelier Exemple SAS"),
    ("FACTURX_SELLER_SIREN", "111111118"),
    ("FACTURX_SELLER_VAT_NUMBER", "FR44111111118"),
    ("FACTURX_SELLER_LEGAL_FORM", "SAS au capital de 10 000 €"),
    ("FACTURX_SELLER_STREET", "12 rue des Lilas"),
    ("FACTURX_SELLER_POST_CODE", "69003"),
    ("FACTURX_SELLER_CITY", "Lyon"),
    ("FACTURX_SELLER_EMAIL", "factures@atelier-exemple.fr"),
    ("FACTURX_IBAN", "FR7630006000011234567890189"),
    ("FACTURX_BIC", "AGRIFRPPXXX"),
];

/// The plateforme agréée the tests fake.
pub const PLATFORM: [(&str, &str); 4] = [
    (
        "FACTURX_PLATFORM_FLOW_URL",
        "https://api.pa.test/flow-service",
    ),
    (
        "FACTURX_PLATFORM_DIRECTORY_URL",
        "https://api.pa.test/directory-service",
    ),
    ("FACTURX_PLATFORM_TOKEN", "test-token"),
    ("FACTURX_PLATFORM_ID", "0042"),
];

/// A fresh application on an in-memory database, without a platform.
pub fn create() -> Application {
    configure().create()
}

/// The same, with the faked platform configured.
pub fn create_with_platform() -> Application {
    configure().with_envs(PLATFORM).create()
}

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("CACHE_STORE", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("SESSION_DRIVER", "memory"),
            ("MAIL_MAILER", "log"),
        ])
        .with_envs(SELLER)
}
