//! Amounts read from JSON as numbers or strings.
//!
//! Laravel turns on `serde_json`'s `arbitrary_precision`, under which a JSON number reaches
//! `rust_decimal` as a map. Reading through [`serde_json::Number`] accepts both spellings, and a
//! string keeps every digit of an amount.

use std::str::FromStr;

use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, de::Error as _};

#[derive(Deserialize)]
#[serde(untagged)]
enum Raw {
    Text(String),
    Number(serde_json::Number),
}

const EXPECTED: &str = "[FX-NUMBER] un nombre est attendu (12.5 ou \"12.5\")";

fn parse<E: serde::de::Error>(raw: Raw) -> Result<Decimal, E> {
    let text = match raw {
        Raw::Text(text) => text,
        Raw::Number(number) => number.to_string(),
    };
    let text = text.trim();
    Decimal::from_str(text)
        .or_else(|_| Decimal::from_scientific(text))
        .map_err(|_| {
            E::custom(format!(
                "[FX-NUMBER] « {text} » n'est pas un nombre : écrivez 12.5 ou \"12.5\", avec un point, sans espace ni symbole."
            ))
        })
}

pub(crate) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Decimal, D::Error> {
    parse(Raw::deserialize(deserializer).map_err(|_| D::Error::custom(EXPECTED))?)
}

pub(crate) fn deserialize_option<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Decimal>, D::Error> {
    Option::<Raw>::deserialize(deserializer)
        .map_err(|_| D::Error::custom(EXPECTED))?
        // A blank form field means no value.
        .filter(|raw| !matches!(raw, Raw::Text(text) if text.trim().is_empty()))
        .map(parse)
        .transpose()
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;

    #[derive(Deserialize)]
    struct Required {
        #[serde(deserialize_with = "deserialize")]
        value: Decimal,
    }

    #[derive(Deserialize)]
    struct Optional {
        #[serde(default, deserialize_with = "deserialize_option")]
        value: Option<Decimal>,
    }

    fn required(json: &str) -> Result<Decimal, String> {
        serde_json::from_str::<Required>(json)
            .map(|r| r.value)
            .map_err(|e| e.to_string())
    }

    fn optional(json: &str) -> Result<Option<Decimal>, String> {
        serde_json::from_str::<Optional>(json)
            .map(|o| o.value)
            .map_err(|e| e.to_string())
    }

    #[test]
    fn a_number_or_a_string_gives_the_same_amount() {
        assert_eq!(required(r#"{"value": 2.5}"#), Ok(dec!(2.5)));
        assert_eq!(required(r#"{"value": "2.50"}"#), Ok(dec!(2.50)));
        assert_eq!(required(r#"{"value": " 7 "}"#), Ok(dec!(7)));
    }

    #[test]
    fn scientific_notation_is_read() {
        assert_eq!(required(r#"{"value": 1e2}"#), Ok(dec!(100)));
        assert_eq!(required(r#"{"value": "1e2"}"#), Ok(dec!(100)));
    }

    #[test]
    fn a_blank_optional_amount_is_absent() {
        assert_eq!(optional(r#"{"value": ""}"#), Ok(None));
        assert_eq!(optional(r#"{"value": "  "}"#), Ok(None));
        assert_eq!(optional(r#"{"value": null}"#), Ok(None));
        assert_eq!(optional("{}"), Ok(None));
        assert_eq!(optional(r#"{"value": "10"}"#), Ok(Some(dec!(10))));
    }

    #[test]
    fn a_text_that_is_not_a_number_names_itself() {
        let error = required(r#"{"value": "dix"}"#).unwrap_err();
        assert!(error.contains("« dix » n'est pas un nombre"), "{error}");

        let error = optional(r#"{"value": "12,5"}"#).unwrap_err();
        assert!(error.contains("« 12,5 » n'est pas un nombre"), "{error}");
    }

    #[test]
    fn a_boolean_is_not_an_amount() {
        let error = required(r#"{"value": true}"#).unwrap_err();
        assert!(error.contains("un nombre est attendu"), "{error}");
    }
}
