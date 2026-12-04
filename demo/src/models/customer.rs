use facturx_laravel_rust::Address;
use laravel::model::model;
use laravel::time::Timestamp;

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
    pub siren: Option<String>,
    pub vat_number: Option<String>,
    pub email: Option<String>,
    pub street: String,
    pub post_code: String,
    pub city: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Customer {
    /// The customer as the invoice names it: a French business by its SIREN, a private person
    /// by its email address.
    pub fn to_invoice_customer(&self) -> facturx_laravel_rust::Customer {
        let address = Address::new(&self.street, &self.post_code, &self.city);
        let mut customer = match &self.siren {
            Some(siren) => facturx_laravel_rust::Customer::business(&self.name, siren, address),
            None => facturx_laravel_rust::Customer::person(&self.name, address),
        };
        if let Some(vat_number) = &self.vat_number {
            customer = customer.vat_number(vat_number);
        }
        if let Some(email) = &self.email {
            customer = customer.email(email);
        }
        customer
    }
}
