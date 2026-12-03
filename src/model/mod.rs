//! What an invoice is made of, in the terms a French business uses.
//!
//! [`Invoice`] holds what changes from one invoice to the next: the customer and the lines. The
//! seller, who is the same on every invoice, comes from the configuration ([`Seller`]), and so do
//! the payment terms and the VAT regime ([`Settings`]).

mod invoice;
mod line;
mod party;
mod settings;

pub(crate) use invoice::cibs_start;
pub use invoice::{
    CodedNote, Corrects, Delivery, DepositPaid, Exemption, Invoice, Kind, Nature, Payment, Period,
};
pub use line::{Discount, Line};
pub use party::{Address, Customer, Seller};
pub use settings::{
    DEFAULT_EARLY_PAYMENT_DISCOUNT, DEFAULT_LATE_PENALTIES, DEFAULT_TEMPLATE,
    DEFAULT_VAT_FRANCHISE_MENTION, Prefixes, Settings,
};

use crate::identifiers::is_blank;

/// Turns a blank optional value, as an empty form field sends it, into an absent one.
fn tidy(value: &mut Option<String>) {
    if value.as_deref().is_some_and(is_blank) {
        *value = None;
    }
}
