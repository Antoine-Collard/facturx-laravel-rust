use en16931::Date;
use serde::{Deserialize, Deserializer, de::Error as _};

/// An optional date read from JSON, where a blank form field means no date.
pub(crate) fn deserialize_option<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Date>, D::Error> {
    match Option::<String>::deserialize(deserializer)? {
        None => Ok(None),
        Some(text) if text.trim().is_empty() => Ok(None),
        Some(text) => Date::parse(text.trim()).map(Some).map_err(|e| {
            D::Error::custom(format!(
                "[FX-DATE] « {text} » n'est pas une date : écrivez-la AAAA-MM-JJ ({e})."
            ))
        }),
    }
}

/// Today's date in France (Europe/Paris), by the application's clock.
///
/// An invoice is dated where it is issued: at 00:30 in Paris on 1 January, it is already the new
/// year, though UTC is still on 31 December. The clock is the one tests move with `travel_to` and
/// `freeze_time`, so an invoice dated with it follows the test.
///
/// ```no_run
/// # use facturx_laravel_rust::{Address, Customer, Invoice};
/// # let customer = Customer::business(
/// #     "Globex SAS",
/// #     "222222226",
/// #     Address::new("5 avenue des Tilleuls", "75011", "Paris"),
/// # );
/// let invoice = Invoice::new("F-2026-00042", facturx_laravel_rust::today(), customer);
/// ```
///
/// # Panics
///
/// Only if the application's clock holds an invalid calendar date.
#[must_use]
pub fn today() -> Date {
    let now = laravel::now();
    // The time zone database is bundled with Laravel Rust, so the lookup does not fail in practice.
    let today = now
        .in_tz("Europe/Paris")
        .map_or_else(|_| now.date(), |paris| paris.date());
    let month = u8::try_from(today.month()).expect("a month is 1 to 12");
    let day = u8::try_from(today.day()).expect("a day is 1 to 31");
    Date::new(i32::from(today.year()), month, day).expect("the clock holds a valid date")
}
