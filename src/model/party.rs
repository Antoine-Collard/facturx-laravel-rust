use serde::{Deserialize, Serialize};

use super::tidy;

/// A postal address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs, reason = "plain address fields")]
pub struct Address {
    pub street: String,
    /// Building, floor, PO box.
    #[serde(default)]
    pub line2: Option<String>,
    pub post_code: String,
    pub city: String,
    /// ISO 3166-1 alpha-2 code; `FR` by default.
    #[serde(default = "france")]
    pub country: String,
}

fn france() -> String {
    "FR".to_owned()
}

impl Address {
    /// An address in France.
    #[must_use]
    pub fn new(
        street: impl Into<String>,
        post_code: impl Into<String>,
        city: impl Into<String>,
    ) -> Self {
        Self {
            street: street.into(),
            line2: None,
            post_code: post_code.into(),
            city: city.into(),
            country: france(),
        }
    }

    /// The same address in another country.
    #[must_use]
    pub fn in_country(mut self, country: impl Into<String>) -> Self {
        self.country = country.into();
        self
    }

    /// Adds a second address line.
    #[must_use]
    pub fn line2(mut self, line: impl Into<String>) -> Self {
        self.line2 = Some(line.into());
        self
    }

    /// The lines as printed on the invoice; the country only outside France and its overseas
    /// departments, whose post code already says where they are.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![self.street.clone()];
        lines.extend(self.line2.clone());
        lines.push(format!("{} {}", self.post_code, self.city));
        if !crate::french::FRENCH_COUNTRIES.contains(&self.country.as_str()) {
            lines.push(self.country.clone());
        }
        lines
    }
}

impl Default for Address {
    /// An empty address in France, to fill in with struct update syntax.
    fn default() -> Self {
        Self::new("", "", "")
    }
}

/// The business issuing the invoice. Usually built from the configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs, reason = "plain seller fields")]
pub struct Seller {
    /// Company name (raison sociale), or the entrepreneur's name.
    pub name: String,
    /// Nine digits.
    pub siren: String,
    /// The establishment issuing the invoice.
    #[serde(default)]
    pub siret: Option<String>,
    /// Intra-community VAT number. Absent only under the VAT franchise.
    #[serde(default)]
    pub vat_number: Option<String>,
    /// Legal form and share capital, e.g. `SAS au capital de 10 000 €`. An individual entrepreneur
    /// puts `EI` here and also in [`name`](Self::name): `Jeanne Martin EI`.
    #[serde(default)]
    pub legal_form: Option<String>,
    /// The trade or crafts register entry, with the city of its registry: `RCS Lyon 111 111 118`,
    /// `RM 69`. Mandatory for a registered business (Code de commerce, art. R123-237).
    #[serde(default)]
    pub registration: Option<String>,
    /// Registered office.
    pub address: Address,
    /// Billing e-mail address.
    #[serde(default)]
    pub email: Option<String>,
    /// The seller's address in the e-invoicing directory (BT-34, scheme 0225): the SIREN followed
    /// by `_` (`SIREN_SIRET`, `SIREN_SUFFIXE`…), in letters, digits and `+ - _ /`. The SIREN itself
    /// when absent.
    #[serde(default)]
    pub electronic_address: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    /// The account the customer pays to.
    #[serde(default)]
    pub iban: Option<String>,
    #[serde(default)]
    pub bic: Option<String>,
    /// The SEPA creditor identifier (ICS, BT-90), `FR72ZZZ123456`: needed to invoice by direct
    /// debit.
    #[serde(default)]
    pub sepa_creditor_id: Option<String>,
}

impl Seller {
    /// Blank optional fields become absent.
    pub(crate) fn tidy(&mut self) {
        for field in [
            &mut self.siret,
            &mut self.vat_number,
            &mut self.legal_form,
            &mut self.registration,
            &mut self.email,
            &mut self.electronic_address,
            &mut self.phone,
            &mut self.iban,
            &mut self.bic,
            &mut self.sepa_creditor_id,
        ] {
            tidy(field);
        }
    }
}

/// The customer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs, reason = "plain customer fields")]
pub struct Customer {
    /// Company name, or the person's name.
    pub name: String,
    /// A business rather than a private person. A French business must be invoiced with its SIREN,
    /// and owes the recovery indemnity when it pays late.
    pub business: bool,
    /// For a French business.
    #[serde(default)]
    pub siren: Option<String>,
    /// Intra-community VAT number.
    #[serde(default)]
    pub vat_number: Option<String>,
    /// Billing address.
    pub address: Address,
    #[serde(default)]
    pub email: Option<String>,
    /// For a French business: its address in the e-invoicing directory (BT-49, scheme 0225): the
    /// SIREN followed by `_` (`SIREN_SIRET`, `SIREN_SUFFIXE`…), in letters, digits and `+ - _ /`.
    /// The SIREN itself when absent. Other customers have no such address; their e-mail is carried
    /// instead.
    #[serde(default)]
    pub electronic_address: Option<String>,
}

impl Customer {
    /// A business customer.
    #[must_use]
    pub fn business(name: impl Into<String>, siren: impl Into<String>, address: Address) -> Self {
        Self {
            name: name.into(),
            business: true,
            siren: Some(siren.into()),
            vat_number: None,
            address,
            email: None,
            electronic_address: None,
        }
    }

    /// A business outside France, which has no SIREN: give its country with
    /// [`Address::in_country`] and its VAT number with [`vat_number`](Self::vat_number).
    #[must_use]
    pub fn foreign_business(name: impl Into<String>, address: Address) -> Self {
        Self {
            business: true,
            ..Self::person(name, address)
        }
    }

    /// A private person.
    #[must_use]
    pub fn person(name: impl Into<String>, address: Address) -> Self {
        Self {
            name: name.into(),
            business: false,
            siren: None,
            vat_number: None,
            address,
            email: None,
            electronic_address: None,
        }
    }

    /// A business in France, overseas departments included: French commercial law applies to it.
    pub(crate) fn is_french_business(&self) -> bool {
        self.business && crate::french::FRENCH_COUNTRIES.contains(&self.address.country.as_str())
    }

    /// A business where the B2B e-invoicing flow applies: in France, except French Guiana and
    /// Mayotte, where VAT does not apply and sales are e-reported.
    pub(crate) fn is_in_e_invoicing_flow(&self) -> bool {
        self.business
            && crate::french::E_INVOICING_COUNTRIES.contains(&self.address.country.as_str())
    }

    /// Sets the customer's address in the e-invoicing directory, when it is not its SIREN.
    #[must_use]
    pub fn electronic_address(mut self, address: impl Into<String>) -> Self {
        self.electronic_address = Some(address.into());
        self
    }

    /// Sets the customer's VAT number.
    #[must_use]
    pub fn vat_number(mut self, vat_number: impl Into<String>) -> Self {
        self.vat_number = Some(vat_number.into());
        self
    }

    /// Sets the customer's e-mail address.
    #[must_use]
    pub fn email(mut self, email: impl Into<String>) -> Self {
        self.email = Some(email.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_foreign_address_prints_its_country() {
        let address = Address::new("Hauptstraße 1", "10115", "Berlin").in_country("DE");
        assert_eq!(address.lines(), ["Hauptstraße 1", "10115 Berlin", "DE"]);
    }

    #[test]
    fn an_address_in_an_overseas_department_prints_no_country() {
        let address = Address::new("10 rue de Paris", "97400", "Saint-Denis").in_country("RE");
        assert_eq!(address.lines(), ["10 rue de Paris", "97400 Saint-Denis"]);
    }
}
