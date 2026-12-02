//! Dates and amounts the French way.

use en16931::Date;
use rust_decimal::Decimal;

/// `dd/mm/yyyy`.
pub(crate) fn french_date(date: Date) -> String {
    format!("{:02}/{:02}/{:04}", date.day(), date.month(), date.year())
}

/// A decimal with a comma and grouped thousands, keeping at least `min_scale` decimals.
pub(crate) fn french_number(value: Decimal, min_scale: u32) -> String {
    let mut value = value.normalize();
    if value.scale() < min_scale {
        value.rescale(min_scale);
    }
    let text = value.abs().to_string();
    let (int, frac) = text.split_once('.').unwrap_or((&text, ""));
    let mut grouped = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push('\u{a0}');
        }
        grouped.push(c);
    }
    // The minus sign, as in the discounts: `−500,00 €`.
    let sign = if value.is_sign_negative() && !value.is_zero() {
        "\u{2212}"
    } else {
        ""
    };
    if frac.is_empty() {
        format!("{sign}{grouped}")
    } else {
        format!("{sign}{grouped},{frac}")
    }
}

/// An amount with its currency symbol: `1 234,50 €`.
pub(crate) fn money(value: Decimal, currency: &str) -> String {
    let symbol = if currency == "EUR" { "€" } else { currency };
    format!("{}\u{a0}{symbol}", french_number(value, 2))
}

pub(crate) fn percent(value: Decimal) -> String {
    format!("{}\u{a0}%", french_number(value, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::dec;

    #[test]
    fn amounts_print_the_french_way() {
        assert_eq!(money(dec!(1234.5), "EUR"), "1\u{a0}234,50\u{a0}€");
        assert_eq!(money(dec!(1234567), "EUR"), "1\u{a0}234\u{a0}567,00\u{a0}€");
        assert_eq!(money(dec!(-12.3), "EUR"), "\u{2212}12,30\u{a0}€");
        assert_eq!(money(dec!(0), "USD"), "0,00\u{a0}USD");
    }

    #[test]
    fn rates_and_quantities_drop_trailing_zeros() {
        assert_eq!(percent(dec!(5.50)), "5,5\u{a0}%");
        assert_eq!(percent(dec!(20)), "20\u{a0}%");
        assert_eq!(french_number(dec!(1.250), 0), "1,25");
    }

    #[test]
    fn numbers_group_thousands_and_sign_only_what_is_not_zero() {
        assert_eq!(french_number(dec!(0), 2), "0,00");
        assert_eq!(french_number(dec!(-0.00), 2), "0,00");
        assert_eq!(french_number(dec!(999), 0), "999");
        assert_eq!(french_number(dec!(1000), 0), "1\u{a0}000");
        assert_eq!(
            french_number(dec!(-1234567.891), 0),
            "\u{2212}1\u{a0}234\u{a0}567,891"
        );
        assert_eq!(french_number(dec!(-0.5), 0), "\u{2212}0,5");
    }

    #[test]
    fn dates_print_day_first() {
        assert_eq!(french_date(Date::new(2026, 3, 9).unwrap()), "09/03/2026");
    }
}
