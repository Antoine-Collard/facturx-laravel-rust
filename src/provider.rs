use en16931::validation::rules::xrechnung::is_valid_iban;
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::config::FacturXConfig;
use crate::identifiers::{
    MAX_REFERENCE_LENGTH, address_problem, has_reference_characters, is_blank,
    is_valid_sepa_creditor_id, is_valid_siren, is_valid_siret,
};
use crate::service::FacturX;

// The `facturx_sequences` table that gap-free numbering keeps its counters in.
#[cfg(feature = "database")]
laravel::db::migrations!(fn migrations = "database/migrations");

/// Registers [`FacturX`], the `facturx` configuration and the `facturx:*` commands.
///
/// ```no_run
/// # use laravel::testing::prelude::*;
/// # let _ =
/// Application::configure().with_providers(|providers| {
///     providers.add(facturx_laravel_rust::FacturXServiceProvider);
/// })
/// # ;
/// ```
#[derive(Debug)]
pub struct FacturXServiceProvider;

impl ServiceProvider for FacturXServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(async |app| {
            let config = app.config().section::<FacturXConfig>();
            Ok(FacturX::from_config(config).with_resources(app.config().app.resource_path("pdf")))
        });
        // The plateforme agréée, built on first injection from the FACTURX_PLATFORM_* variables.
        app.singleton(async |app| Ok(app.config().section::<FacturXConfig>().platform()?));
        // Loaded on first injection, from the cache that `laravel facturx:rules` fills.
        #[cfg(feature = "official-rules")]
        app.singleton(async |_| Ok(crate::OfficialRules::load()?));
        app.discover(env!("CARGO_CRATE_NAME"));
        #[cfg(feature = "database")]
        app.migrations().add(migrations());
    }

    /// Refuses to boot on a SIREN, SIRET, IBAN, electronic address or number prefix that cannot be
    /// right, rather than on the first invoice.
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "`ServiceProvider::boot` is async, and the check has nothing to await"
    )]
    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let config = app.config().section::<FacturXConfig>();
        check(config.seller_siren.as_deref(), is_valid_siren, |v| {
            format!(
                "[FX-BOOT-SIREN] FACTURX_SELLER_SIREN « {v} » n'est pas un SIREN valide : 9 chiffres, clé de contrôle exacte. Corrigez-le dans .env."
            )
        })?;
        check(config.seller_siret.as_deref(), is_valid_siret, |v| {
            format!(
                "[FX-BOOT-SIRET] FACTURX_SELLER_SIRET « {v} » n'est pas un SIRET valide : 14 chiffres, les 9 premiers sont FACTURX_SELLER_SIREN. Corrigez-le dans .env, ou retirez-le."
            )
        })?;
        check(config.iban.as_deref(), is_valid_iban, |v| {
            format!(
                "[FX-BOOT-IBAN] FACTURX_IBAN « {v} » n'est pas un IBAN valide (clé de contrôle fausse). Corrigez-le dans .env."
            )
        })?;
        check(
            config.sepa_creditor_id.as_deref(),
            is_valid_sepa_creditor_id,
            |v| {
                format!(
                    "[FX-BOOT-CREDITOR-ID] FACTURX_SEPA_CREDITOR_ID « {v} » n'est pas un identifiant créancier SEPA valide (FR72ZZZ123456 : pays, clé de contrôle, code activité, identifiant). Corrigez-le dans .env, tel que votre banque l'a attribué, ou retirez-le."
                )
            },
        )?;
        let siren = config.seller_siren.as_deref().filter(|s| !is_blank(s));
        check(
            config.seller_electronic_address.as_deref(),
            |address| address_problem(address, siren).is_none(),
            |v| {
                format!(
                    "[FX-BOOT-ADDRESS] FACTURX_SELLER_ELECTRONIC_ADDRESS « {v} » ne peut pas être l'adresse électronique du vendeur : elle doit commencer par FACTURX_SELLER_SIREN et n'avoir que des lettres, chiffres et + - _ / (ni espace ni point). Corrigez-la dans .env, ou retirez-la pour utiliser le SIREN."
                )
            },
        )?;
        let prefixes = [
            ("FACTURX_PREFIX", &config.prefix),
            ("FACTURX_CREDIT_NOTE_PREFIX", &config.credit_note_prefix),
            ("FACTURX_DEPOSIT_PREFIX", &config.deposit_prefix),
        ];
        for (variable, prefix) in prefixes {
            check(Some(prefix), is_valid_prefix, |v| {
                format!(
                    "[FX-BOOT-PREFIX] {variable} « {v} » ne peut pas commencer un numéro de facture : {MAX_PREFIX_LENGTH} caractères au plus, faits de lettres, chiffres et + - _ / (ni espace ni point). Corrigez-le dans .env."
                )
            })?;
        }
        Ok(())
    }
}

/// The longest prefix that leaves room for `-2026-00001` within the 35 characters of a number.
pub(crate) const MAX_PREFIX_LENGTH: usize = MAX_REFERENCE_LENGTH - "-2026-00001".len();

/// Whether numbers made with this prefix, `F-2026-00042`, are valid in the French flow.
pub(crate) fn is_valid_prefix(prefix: &str) -> bool {
    prefix.chars().count() <= MAX_PREFIX_LENGTH && has_reference_characters(prefix)
}

/// A set value must be valid, or `refusal` words the error; an unset or blank one is left to the
/// seller check.
fn check(
    value: Option<&str>,
    valid: impl Fn(&str) -> bool,
    refusal: impl FnOnce(&str) -> String,
) -> laravel::Result<()> {
    match value.filter(|v| !is_blank(v)) {
        Some(value) if !valid(value) => Err(laravel::Error::msg(refusal(value))),
        _ => Ok(()),
    }
}
