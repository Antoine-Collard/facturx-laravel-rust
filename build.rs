//! Rebuilds the crate when a migration is added, since `laravel::db::migrations!` embeds them.

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
}
