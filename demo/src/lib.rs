//! A Laravel Rust shop that invoices its orders with `facturx-laravel-rust`.

mod app;
pub mod billing;
pub mod config;
pub mod http;
pub mod models;
pub mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod testing;

pub use app::{configure, create};
