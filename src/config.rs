use laravel::config::Section;

use crate::error::Error;
use crate::identifiers::is_blank;
use crate::model::{Address, Prefixes, Seller, Settings};
use crate::platform::{Credentials, Platform};

/// The `facturx` configuration, read from the environment.
///
/// The seller needs at least `FACTURX_SELLER_NAME`, `FACTURX_SELLER_SIREN` and the address; set the
/// rest as your invoices require. Override fields in `src/app.rs` with `with_config`.
#[derive(Debug, Clone, Section)]
#[allow(
    missing_docs,
    reason = "each field is documented by its environment variable"
)]
pub struct FacturXConfig {
    #[env("FACTURX_SELLER_NAME")]
    pub seller_name: Option<String>,
    #[env("FACTURX_SELLER_SIREN")]
    pub seller_siren: Option<String>,
    #[env("FACTURX_SELLER_SIRET")]
    pub seller_siret: Option<String>,
    #[env("FACTURX_SELLER_VAT_NUMBER")]
    pub seller_vat_number: Option<String>,
    /// Legal form and share capital, e.g. `SAS au capital de 10 000 €`.
    #[env("FACTURX_SELLER_LEGAL_FORM")]
    pub seller_legal_form: Option<String>,
    /// The register entry, e.g. `RCS Lyon 111 111 118`.
    #[env("FACTURX_SELLER_REGISTRATION")]
    pub seller_registration: Option<String>,
    #[env("FACTURX_SELLER_STREET")]
    pub seller_street: Option<String>,
    #[env("FACTURX_SELLER_POST_CODE")]
    pub seller_post_code: Option<String>,
    #[env("FACTURX_SELLER_CITY")]
    pub seller_city: Option<String>,
    #[env("FACTURX_SELLER_COUNTRY", default = "FR")]
    pub seller_country: String,
    #[env("FACTURX_SELLER_EMAIL")]
    pub seller_email: Option<String>,
    /// The address registered in the e-invoicing directory; the SIREN when unset.
    #[env("FACTURX_SELLER_ELECTRONIC_ADDRESS")]
    pub seller_electronic_address: Option<String>,
    #[env("FACTURX_SELLER_PHONE")]
    pub seller_phone: Option<String>,
    #[env("FACTURX_IBAN")]
    pub iban: Option<String>,
    #[env("FACTURX_BIC")]
    pub bic: Option<String>,
    /// The SEPA creditor identifier (ICS), to invoice by direct debit.
    #[env("FACTURX_SEPA_CREDITOR_ID")]
    pub sepa_creditor_id: Option<String>,
    #[env("FACTURX_PAYMENT_DAYS", default = 30)]
    pub payment_days: u16,
    #[env("FACTURX_VAT_FRANCHISE", default = false)]
    pub vat_franchise: bool,
    #[env("FACTURX_VAT_ON_DEBITS", default = false)]
    pub vat_on_debits: bool,
    /// The franchise mention; `TVA non applicable, art. 293 B du code général des impôts` by default.
    #[env("FACTURX_VAT_FRANCHISE_MENTION")]
    pub vat_franchise_mention: Option<String>,
    /// The legal floor by default.
    #[env("FACTURX_LATE_PENALTIES")]
    pub late_penalties: Option<String>,
    /// The early-payment discount conditions; `néant` by default.
    #[env("FACTURX_EARLY_PAYMENT_DISCOUNT")]
    pub early_payment_discount: Option<String>,
    /// A dotted path in `resources/pdf`.
    #[env("FACTURX_TEMPLATE", default = "facturx.invoice")]
    pub template: String,
    #[env("FACTURX_PREFIX", default = "F")]
    pub prefix: String,
    #[env("FACTURX_CREDIT_NOTE_PREFIX", default = "A")]
    pub credit_note_prefix: String,
    #[env("FACTURX_DEPOSIT_PREFIX", default = "FA")]
    pub deposit_prefix: String,
    #[env("FACTURX_DISK", default = "local")]
    pub disk: String,
    #[env("FACTURX_DIRECTORY", default = "factures")]
    pub directory: String,
    /// The platform's Flow Service (AFNOR XP Z12-013), without `/v1`.
    #[env("FACTURX_PLATFORM_FLOW_URL")]
    pub platform_flow_url: Option<String>,
    /// The platform's Directory Service, without `/v1`.
    #[env("FACTURX_PLATFORM_DIRECTORY_URL")]
    pub platform_directory_url: Option<String>,
    /// A bearer token the platform issued; or the three client variables below.
    #[env("FACTURX_PLATFORM_TOKEN")]
    pub platform_token: Option<String>,
    #[env("FACTURX_PLATFORM_TOKEN_URL")]
    pub platform_token_url: Option<String>,
    #[env("FACTURX_PLATFORM_CLIENT_ID")]
    pub platform_client_id: Option<String>,
    #[env("FACTURX_PLATFORM_CLIENT_SECRET")]
    pub platform_client_secret: Option<String>,
    /// The organization acted for, when a service provider holds the platform account.
    #[env("FACTURX_PLATFORM_ORGANIZATION_ID")]
    pub platform_organization_id: Option<String>,
    /// The platform's registration number (four digits), which e-reporting files and life-cycle
    /// statuses name as their sender.
    #[env("FACTURX_PLATFORM_ID")]
    pub platform_id: Option<String>,
}

impl FacturXConfig {
    /// The seller.
    ///
    /// # Errors
    ///
    /// [`Error::SellerNotConfigured`] naming the missing environment variables.
    pub fn seller(&self) -> Result<Seller, Error> {
        self.seller_or_missing().map_err(Error::SellerNotConfigured)
    }

    /// The seller, or the names of the required variables that are unset or blank.
    pub(crate) fn seller_or_missing(&self) -> Result<Seller, Vec<&'static str>> {
        let required = [
            ("FACTURX_SELLER_NAME", &self.seller_name),
            ("FACTURX_SELLER_SIREN", &self.seller_siren),
            ("FACTURX_SELLER_STREET", &self.seller_street),
            ("FACTURX_SELLER_POST_CODE", &self.seller_post_code),
            ("FACTURX_SELLER_CITY", &self.seller_city),
        ]
        .map(|(name, value)| (name, value.as_ref().filter(|v| !is_blank(v))));
        let [
            Some(name),
            Some(siren),
            Some(street),
            Some(post_code),
            Some(city),
        ] = required.map(|(_, value)| value)
        else {
            return Err(required
                .iter()
                .filter(|(_, value)| value.is_none())
                .map(|(name, _)| *name)
                .collect());
        };
        Ok(Seller {
            name: name.clone(),
            siren: siren.clone(),
            siret: self.seller_siret.clone(),
            vat_number: self.seller_vat_number.clone(),
            legal_form: self.seller_legal_form.clone(),
            registration: self.seller_registration.clone(),
            address: Address::new(street.clone(), post_code.clone(), city.clone())
                .in_country(self.seller_country.clone()),
            email: self.seller_email.clone(),
            electronic_address: self.seller_electronic_address.clone(),
            phone: self.seller_phone.clone(),
            iban: self.iban.clone(),
            bic: self.bic.clone(),
            sepa_creditor_id: self.sepa_creditor_id.clone(),
        })
    }

    /// The application's *plateforme agréée*.
    ///
    /// # Errors
    ///
    /// `FX-PLATFORM-CONFIG` naming what is missing: the Flow Service URL, or credentials (a token,
    /// or a token URL with a client id and secret).
    pub fn platform(&self) -> Result<Platform, Error> {
        let set = |value: &Option<String>| value.clone().filter(|v| !is_blank(v));
        let missing = |what: &str| {
            Error::Platform(format!(
                "[FX-PLATFORM-CONFIG] La plateforme agréée n'est pas configurée : renseignez {what} dans .env (voir docs/platform.md)."
            ))
        };
        let flow_url =
            set(&self.platform_flow_url).ok_or_else(|| missing("FACTURX_PLATFORM_FLOW_URL"))?;
        let credentials = match (
            set(&self.platform_token),
            set(&self.platform_token_url),
            set(&self.platform_client_id),
            set(&self.platform_client_secret),
        ) {
            (Some(token), ..) => Credentials::Token(token),
            (None, Some(token_url), Some(id), Some(secret)) => Credentials::Client {
                token_url,
                id,
                secret,
            },
            _ => {
                return Err(missing(
                    "FACTURX_PLATFORM_TOKEN, ou FACTURX_PLATFORM_TOKEN_URL, FACTURX_PLATFORM_CLIENT_ID et FACTURX_PLATFORM_CLIENT_SECRET",
                ));
            }
        };
        let mut platform = Platform::new(flow_url, credentials);
        if let Some(url) = set(&self.platform_directory_url) {
            platform = platform.with_directory(url);
        }
        if let Some(id) = set(&self.platform_organization_id) {
            platform = platform.for_organization(id);
        }
        Ok(platform)
    }

    /// The payment terms, VAT regime and template.
    #[must_use]
    pub fn settings(&self) -> Settings {
        let defaults = Settings::default();
        // An empty variable in a `.env` file is a blank value, not a choice.
        let or_default = |value: &str, default: String| {
            if is_blank(value) {
                default
            } else {
                value.to_owned()
            }
        };
        Settings {
            payment_days: self.payment_days,
            vat_franchise: self.vat_franchise,
            vat_on_debits: self.vat_on_debits,
            vat_franchise_mention: or_default(
                self.vat_franchise_mention.as_deref().unwrap_or_default(),
                defaults.vat_franchise_mention,
            ),
            late_penalties: or_default(
                self.late_penalties.as_deref().unwrap_or_default(),
                defaults.late_penalties,
            ),
            early_payment_discount: or_default(
                self.early_payment_discount.as_deref().unwrap_or_default(),
                defaults.early_payment_discount,
            ),
            template: self.template.clone(),
            prefixes: Prefixes {
                invoice: or_default(&self.prefix, defaults.prefixes.invoice),
                credit_note: or_default(&self.credit_note_prefix, defaults.prefixes.credit_note),
                deposit: or_default(&self.deposit_prefix, defaults.prefixes.deposit),
            },
            archive_disk: self.disk.clone(),
            archive_directory: self.directory.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the environment gives when nothing is set.
    fn unset() -> FacturXConfig {
        FacturXConfig {
            seller_name: None,
            seller_siren: None,
            seller_siret: None,
            seller_vat_number: None,
            seller_legal_form: None,
            seller_registration: None,
            seller_street: None,
            seller_post_code: None,
            seller_city: None,
            seller_country: "FR".to_owned(),
            seller_email: None,
            seller_electronic_address: None,
            seller_phone: None,
            iban: None,
            bic: None,
            sepa_creditor_id: None,
            payment_days: 30,
            vat_franchise: false,
            vat_on_debits: false,
            vat_franchise_mention: None,
            late_penalties: None,
            early_payment_discount: None,
            template: "facturx.invoice".to_owned(),
            prefix: "F".to_owned(),
            credit_note_prefix: "A".to_owned(),
            deposit_prefix: "FA".to_owned(),
            disk: "local".to_owned(),
            directory: "factures".to_owned(),
            platform_flow_url: None,
            platform_directory_url: None,
            platform_token: None,
            platform_token_url: None,
            platform_client_id: None,
            platform_client_secret: None,
            platform_organization_id: None,
            platform_id: None,
        }
    }

    #[test]
    fn the_platform_needs_its_url_and_credentials() {
        let mut config = unset();
        let error = config.platform().unwrap_err().to_string();
        assert!(error.contains("FACTURX_PLATFORM_FLOW_URL"), "{error}");

        config.platform_flow_url = Some("https://pa.example/flow-service".to_owned());
        let error = config.platform().unwrap_err().to_string();
        assert!(error.contains("FACTURX_PLATFORM_TOKEN"), "{error}");

        config.platform_token_url = Some("https://pa.example/token".to_owned());
        config.platform_client_id = Some("app".to_owned());
        config.platform_client_secret = Some("secret".to_owned());
        assert!(config.platform().is_ok());
        config.platform_client_secret = None;
        config.platform_token = Some("jwt".to_owned());
        assert!(config.platform().is_ok());
    }

    #[test]
    fn the_environment_defaults_are_the_default_settings() {
        assert_eq!(unset().settings(), Settings::default());
    }

    #[test]
    fn blank_penalties_and_prefixes_fall_back_to_the_defaults() {
        let config = FacturXConfig {
            late_penalties: Some("  ".to_owned()),
            prefix: String::new(),
            credit_note_prefix: " ".to_owned(),
            deposit_prefix: "\t".to_owned(),
            ..unset()
        };

        assert_eq!(config.settings(), Settings::default());
    }

    #[test]
    fn set_penalties_and_prefixes_are_kept() {
        let config = FacturXConfig {
            late_penalties: Some("Intérêts de 10 %".to_owned()),
            prefix: "FAC".to_owned(),
            ..unset()
        };
        let settings = config.settings();

        assert_eq!(settings.late_penalties, "Intérêts de 10 %");
        assert_eq!(settings.prefixes.invoice, "FAC");
    }

    #[test]
    fn a_seller_without_configuration_names_every_missing_variable_in_order() {
        let Error::SellerNotConfigured(missing) = unset().seller().unwrap_err() else {
            panic!("expected SellerNotConfigured");
        };
        assert_eq!(
            missing,
            [
                "FACTURX_SELLER_NAME",
                "FACTURX_SELLER_SIREN",
                "FACTURX_SELLER_STREET",
                "FACTURX_SELLER_POST_CODE",
                "FACTURX_SELLER_CITY",
            ]
        );
    }

    #[test]
    fn a_blank_required_variable_counts_as_missing() {
        let config = FacturXConfig {
            seller_name: Some("Atelier".to_owned()),
            seller_siren: Some("111111118".to_owned()),
            seller_street: Some(" ".to_owned()),
            seller_post_code: Some("69003".to_owned()),
            seller_city: Some("Lyon".to_owned()),
            ..unset()
        };

        assert_eq!(
            config.seller_or_missing().unwrap_err(),
            ["FACTURX_SELLER_STREET"]
        );
    }
}
