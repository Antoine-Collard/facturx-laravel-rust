use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

fn round_cents(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

/// One line of the invoice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    /// What is sold.
    pub description: String,
    /// How many.
    #[serde(deserialize_with = "crate::decimal::deserialize")]
    pub quantity: Decimal,
    /// A UN/ECE Recommendation 20 code: `C62` (one), `HUR` (hour), `DAY`, `MON`…
    #[serde(default = "default_unit")]
    pub unit: String,
    /// Before VAT.
    #[serde(deserialize_with = "crate::decimal::deserialize")]
    pub unit_price: Decimal,
    /// In percent: 20, 10, 5.5, 2.1 or 0.
    #[serde(deserialize_with = "crate::decimal::deserialize")]
    pub vat_rate: Decimal,
    /// A discount on this line.
    #[serde(default)]
    pub discount: Option<Discount>,
}

/// `C62`, one item: the unit of a line that names none.
fn default_unit() -> String {
    "C62".to_owned()
}

impl Line {
    /// A line of `quantity` items at `unit_price` before VAT, taxed at `vat_rate` percent.
    #[must_use]
    pub fn new(
        description: impl Into<String>,
        quantity: Decimal,
        unit_price: Decimal,
        vat_rate: Decimal,
    ) -> Self {
        Self {
            description: description.into(),
            quantity,
            unit: default_unit(),
            unit_price,
            vat_rate,
            discount: None,
        }
    }

    /// Sets the unit, as a UN/ECE Recommendation 20 code.
    #[must_use]
    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = unit.into();
        self
    }

    /// Takes a discount off this line.
    #[must_use]
    pub fn discount(mut self, discount: Discount) -> Self {
        self.discount = Some(discount);
        self
    }

    /// Quantity × unit price, rounded to the cent; `None` when it overflows.
    #[must_use]
    pub fn gross_amount(&self) -> Option<Decimal> {
        self.quantity.checked_mul(self.unit_price).map(round_cents)
    }

    /// The discount on this line, in currency; zero without one, `None` when it cannot apply.
    #[must_use]
    pub fn discount_amount(&self) -> Option<Decimal> {
        match &self.discount {
            None => Some(Decimal::ZERO),
            Some(discount) => discount.on(self.gross_amount()?),
        }
    }

    /// The line total before VAT, discount taken off, rounded to the cent; `None` when it
    /// overflows or the discount cannot apply.
    #[must_use]
    pub fn net_amount(&self) -> Option<Decimal> {
        Some(self.gross_amount()? - self.discount_amount()?)
    }
}

/// A discount (remise): a percentage of the amount it applies to, or a fixed amount.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Discount {
    /// The percentage taken off.
    #[serde(default, deserialize_with = "crate::decimal::deserialize_option")]
    pub percent: Option<Decimal>,
    /// The amount taken off, before VAT, when it is not a percentage.
    #[serde(default, deserialize_with = "crate::decimal::deserialize_option")]
    pub amount: Option<Decimal>,
    /// Why, as printed: `Remise fidélité`.
    #[serde(default = "discount_reason")]
    pub reason: String,
}

fn discount_reason() -> String {
    "Remise".to_owned()
}

impl Discount {
    /// `percent` % off.
    #[must_use]
    pub fn percent(percent: Decimal) -> Self {
        Self {
            percent: Some(percent),
            amount: None,
            reason: discount_reason(),
        }
    }

    /// A fixed amount off, before VAT.
    #[must_use]
    pub fn amount(amount: Decimal) -> Self {
        Self {
            percent: None,
            amount: Some(amount),
            reason: discount_reason(),
        }
    }

    /// Sets the reason printed beside it.
    #[must_use]
    pub fn reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = reason.into();
        self
    }

    /// The amount taken off `base`, rounded to the cent, with the sign of the base; `None` when it
    /// cannot be computed, has the wrong sign, or is larger than the base.
    #[must_use]
    pub fn on(&self, base: Decimal) -> Option<Decimal> {
        let off = match (self.percent, self.amount) {
            (Some(percent), None) => round_cents(base.checked_mul(percent)? / Decimal::ONE_HUNDRED),
            (None, Some(amount)) => round_cents(amount),
            _ => return None,
        };
        let (low, high) = if base.is_sign_negative() {
            (base, Decimal::ZERO)
        } else {
            (Decimal::ZERO, base)
        };
        (low..=high).contains(&off).then_some(off)
    }

    /// Whether it has exactly one of a percentage and an amount.
    pub(crate) fn is_well_formed(&self) -> bool {
        self.percent.is_some() != self.amount.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::dec;

    #[test]
    fn a_line_total_is_rounded_half_away_from_zero() {
        assert_eq!(
            Line::new("x", dec!(3), dec!(0.335), dec!(20)).net_amount(),
            Some(dec!(1.01))
        );
        assert_eq!(
            Line::new("x", dec!(1), dec!(0.125), dec!(20)).net_amount(),
            Some(dec!(0.13))
        );
    }

    #[test]
    fn a_line_total_too_large_to_compute_is_none_not_a_panic() {
        assert_eq!(
            Line::new("x", Decimal::MAX, dec!(2), dec!(20)).net_amount(),
            None
        );
    }

    #[test]
    fn a_discount_takes_off_up_to_the_whole_base() {
        assert_eq!(Discount::percent(dec!(100)).on(dec!(80)), Some(dec!(80.00)));
        assert_eq!(Discount::percent(dec!(100.01)).on(dec!(80)), None);
        assert_eq!(Discount::amount(dec!(80)).on(dec!(80)), Some(dec!(80.00)));
        assert_eq!(Discount::amount(dec!(80.01)).on(dec!(80)), None);
    }

    #[test]
    fn a_negative_discount_is_none() {
        assert_eq!(Discount::amount(dec!(-5)).on(dec!(80)), None);
        assert_eq!(Discount::percent(dec!(-5)).on(dec!(80)), None);
    }

    #[test]
    fn a_discount_needs_exactly_one_of_percent_and_amount() {
        let both = Discount {
            percent: Some(dec!(10)),
            amount: Some(dec!(5)),
            ..Discount::percent(dec!(10))
        };
        let neither = Discount {
            percent: None,
            ..Discount::percent(dec!(10))
        };

        assert_eq!(both.on(dec!(80)), None);
        assert_eq!(neither.on(dec!(80)), None);
        assert!(!both.is_well_formed() && !neither.is_well_formed());
    }

    #[test]
    fn a_percentage_of_a_negative_base_is_negative() {
        assert_eq!(
            Discount::percent(dec!(10)).on(dec!(-100)),
            Some(dec!(-10.00))
        );
        assert_eq!(
            Discount::percent(dec!(100)).on(dec!(-100)),
            Some(dec!(-100.00))
        );
        assert_eq!(Discount::percent(dec!(100.01)).on(dec!(-100)), None);
        assert_eq!(Discount::percent(dec!(10)).on(Decimal::ZERO), Some(dec!(0)));
    }
}
