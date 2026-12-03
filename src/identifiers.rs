//! SIREN, SIRET and French VAT numbers.
//!
//! A SIREN is nine digits with a Luhn check digit; a SIRET is the SIREN followed by a five-digit
//! establishment number, Luhn-checked over all fourteen. La Poste is the one exception: its
//! establishments share the SIREN `356000000`, and their SIRET is valid when the sum of its digits
//! is a multiple of five. A French VAT number is `FR`, a two-digit key computed from the SIREN,
//! then the SIREN.
//!
//! ```
//! use facturx_laravel_rust::identifiers;
//!
//! assert!(identifiers::is_valid_siren("111 111 118"));
//! assert_eq!(identifiers::vat_number("111111118").as_deref(), Some("FR44111111118"));
//! ```

/// La Poste's SIREN, whose establishments follow their own SIRET rule.
const LA_POSTE: &str = "356000000";

/// The scheme of a SIREN in the ISO 6523 ICD list (SIRENE).
pub(crate) const SIREN_SCHEME: &str = "0002";
/// The scheme of a SIRET in the ISO 6523 ICD list.
pub(crate) const SIRET_SCHEME: &str = "0009";
/// The scheme of an electronic address in the French e-invoicing directory (ISO 6523 ICD 0225).
pub(crate) const ADDRESS_SCHEME: &str = "0225";
/// The longest invoice number, and invoice reference, the French rules accept (BR-FR-01, BR-FR-02).
pub(crate) const MAX_REFERENCE_LENGTH: usize = 35;
/// The VATEX code of the VAT franchise.
pub(crate) const FRANCHISE_CODE: &str = "VATEX-FR-FRANCHISE";

/// Whether the value is made only of letters, digits and `+ - _ /`, as BR-FR-01, BR-FR-02 and
/// BR-FR-23 want invoice numbers and 0225 addresses.
pub(crate) fn has_reference_characters(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '_' | '/'))
}

/// Whether a value is a valid invoice number or invoice reference for the French flow.
pub(crate) fn is_valid_reference(value: &str) -> bool {
    value.chars().count() <= MAX_REFERENCE_LENGTH && has_reference_characters(value)
}

/// What is wrong with a 0225 electronic address of the party with this SIREN, if anything.
pub(crate) fn address_problem(address: &str, siren: Option<&str>) -> Option<&'static str> {
    if !has_reference_characters(address) {
        return Some(
            "ne respecte pas le format autorisé (lettres, chiffres, + - _ / ; ni espace ni point)",
        );
    }
    // The directory's forms: SIREN, SIREN_SIRET, SIREN_SIRET_CODEROUTAGE, SIREN_SUFFIXE (XP Z12-014,
    // annex A, § « adresses de facturation électroniques »).
    siren
        .map(normalize)
        .filter(|siren| {
            address
                .strip_prefix(siren.as_str())
                .is_none_or(|rest| !rest.is_empty() && !rest.starts_with('_'))
        })
        .map(|_| "doit être le SIREN, ou le SIREN suivi de _ (SIREN_SIRET, SIREN_SUFFIXE…)")
}

/// Whether a value is empty or only whitespace, as a blank form field or `.env` line is.
pub(crate) fn is_blank(value: &str) -> bool {
    value.trim().is_empty()
}

/// The identifier without spaces, dots or dashes, upper-cased.
#[must_use]
pub fn normalize(id: &str) -> String {
    id.chars()
        .filter(|c| !c.is_whitespace() && *c != '.' && *c != '-')
        .flat_map(char::to_uppercase)
        .collect()
}

fn digits(id: &str) -> Option<Vec<u32>> {
    id.chars().map(|c| c.to_digit(10)).collect()
}

fn luhn(digits: &[u32]) -> bool {
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &d)| {
            if i % 2 == 1 {
                let doubled = d * 2;
                if doubled > 9 { doubled - 9 } else { doubled }
            } else {
                d
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

/// Whether `siren` is nine digits with a valid check digit. Spaces are ignored.
#[must_use]
pub fn is_valid_siren(siren: &str) -> bool {
    is_valid_normalized_siren(&normalize(siren))
}

fn is_valid_normalized_siren(siren: &str) -> bool {
    // All zeros passes Luhn, and is the placeholder most likely left in a `.env`.
    siren.len() == 9 && siren != "000000000" && digits(siren).is_some_and(|d| luhn(&d))
}

/// Whether `siret` is fourteen digits with a valid check digit, La Poste's rule included.
#[must_use]
pub fn is_valid_siret(siret: &str) -> bool {
    let siret = normalize(siret);
    let Some(d) = digits(&siret) else {
        return false;
    };
    if d.len() != 14 {
        return false;
    }
    let la_poste = siret.starts_with(LA_POSTE);
    if !la_poste && !is_valid_normalized_siren(&siret[..9]) {
        return false;
    }
    luhn(&d) || (la_poste && d.iter().sum::<u32>().is_multiple_of(5))
}

/// The French VAT number of a company with this SIREN, or `None` for an invalid SIREN.
#[must_use]
pub fn vat_number(siren: &str) -> Option<String> {
    let siren = normalize(siren);
    if !is_valid_normalized_siren(&siren) {
        return None;
    }
    let n: u64 = siren.parse().ok()?;
    let key = (12 + 3 * (n % 97)) % 97;
    Some(format!("FR{key:02}{siren}"))
}

/// What is wrong with a French VAT number, given the SIREN of its holder when known.
///
/// A number that does not start with `FR` is foreign and not checked. A French number is `FR`
/// and eleven characters; with a numeric key, the key must be the one computed from the SIREN,
/// and the SIREN the holder's own. A key with letters, given to entities without a SIREN, is
/// checked for shape only.
#[must_use]
pub fn french_vat_problem(vat: &str, siren: Option<&str>) -> Option<&'static str> {
    let vat = normalize(vat);
    let rest = vat.strip_prefix("FR")?;
    if rest.len() != 11 || !rest.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Some("n'a pas la forme d'un numéro de TVA français (FR + 11 caractères)");
    }
    if !rest.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let tail = &rest[2..];
    if siren.is_some_and(|s| normalize(s) != tail) {
        return Some("ne correspond pas au SIREN");
    }
    (vat_number(tail).as_deref() != Some(vat.as_str())).then_some("a une clé invalide")
}

/// Whether `id` is a SEPA creditor identifier (ICS) with a valid check: the country code, two
/// check digits, a three-character business code that the check skips, then the national
/// identifier. The check digits are computed as an IBAN's, over the national identifier followed by
/// the country code and `00` (EPC262-08). `FR72ZZZ123456`, `DE98ZZZ09999999999`.
#[must_use]
pub fn is_valid_sepa_creditor_id(id: &str) -> bool {
    let id = normalize(id);
    if !(8..=35).contains(&id.len()) || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return false;
    }
    let (country, check, national) = (&id[..2], &id[2..4], &id[7..]);
    if !country.chars().all(|c| c.is_ascii_uppercase()) {
        return false;
    }
    let Ok(check) = check.parse::<u32>() else {
        return false;
    };
    // A letter counts as two digits, A = 10 … Z = 35; every character is alphanumeric here.
    let remainder = national
        .chars()
        .chain(country.chars())
        .chain("00".chars())
        .filter_map(|c| c.to_digit(36))
        .fold(0u32, |remainder, value| {
            let shift = if value < 10 { 10 } else { 100 };
            (remainder * shift + value) % 97
        });
    98 - remainder == check
}

/// A SEPA account printed for the customer: the last four characters only, `···· 0189`.
pub(crate) fn masked_account(iban: &str) -> String {
    let iban = normalize(iban);
    let tail: String = iban
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("···· {tail}")
}

/// A SIREN or SIRET the way it is printed: `111 111 118` or `111 111 118 00019`.
pub(crate) fn group_digits(id: &str) -> String {
    let id = normalize(id);
    if (id.len() != 9 && id.len() != 14) || !id.chars().all(|c| c.is_ascii_digit()) {
        return id;
    }
    let mut out = format!("{} {} {}", &id[0..3], &id[3..6], &id[6..9]);
    if id.len() == 14 {
        out.push(' ');
        out.push_str(&id[9..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_siren_is_nine_digits_with_a_luhn_check_digit() {
        assert!(is_valid_siren("111111118"));
        assert!(is_valid_siren("111 111 118"));
        assert!(is_valid_siren("222222226"));
        assert!(!is_valid_siren("732829321"), "wrong check digit");
        assert!(!is_valid_siren("73282932"), "eight digits");
        assert!(!is_valid_siren("73282932A"), "a letter");
        assert!(!is_valid_siren(""));
    }

    #[test]
    fn a_siret_is_luhn_checked_over_fourteen_digits() {
        assert!(is_valid_siret("11111111800019"));
        assert!(is_valid_siret("111 111 118 00019"));
        assert!(!is_valid_siret("11111111800075"));
        assert!(!is_valid_siret("111111118"));
    }

    #[test]
    fn a_sepa_creditor_id_is_checked_like_an_iban_without_its_business_code() {
        // The Bundesbank's test identifier, and a French one.
        assert!(is_valid_sepa_creditor_id("DE98ZZZ09999999999"));
        assert!(is_valid_sepa_creditor_id("FR72ZZZ123456"));
        assert!(is_valid_sepa_creditor_id("fr72 zzz 123456"));
        // The business code is not part of the check.
        assert!(is_valid_sepa_creditor_id("FR72ABC123456"));
        assert!(
            !is_valid_sepa_creditor_id("DE97ZZZ09999999999"),
            "wrong check"
        );
        assert!(!is_valid_sepa_creditor_id("FR72ZZZ123457"));
        assert!(
            !is_valid_sepa_creditor_id("FR72ZZZ"),
            "no national identifier"
        );
        assert!(!is_valid_sepa_creditor_id("12345678901"));
    }

    #[test]
    fn an_account_is_printed_masked() {
        assert_eq!(
            masked_account("FR76 3000 6000 0112 3456 7890 189"),
            "···· 0189"
        );
    }

    #[test]
    fn la_poste_establishments_follow_the_sum_of_digits_rule() {
        // Not a Luhn number, but its digits sum to 45.
        assert!(is_valid_siret("35600000049837"));
        assert!(!is_valid_siret("35600000049838"));
    }

    #[test]
    fn the_vat_number_key_is_computed_from_the_siren() {
        assert_eq!(vat_number("111111118").as_deref(), Some("FR44111111118"));
        assert_eq!(vat_number("732829321"), None);
    }

    #[test]
    fn identifiers_print_in_groups() {
        assert_eq!(group_digits("111111118"), "111 111 118");
        assert_eq!(group_digits("11111111800019"), "111 111 118 00019");
        assert_eq!(group_digits("123"), "123");
        assert_eq!(
            group_digits("12°34567"),
            "12°34567",
            "a foreign id of nine bytes"
        );
    }

    #[test]
    fn references_and_addresses_follow_the_flux_2_format() {
        assert!(is_valid_reference("F-2026-00042"));
        assert!(is_valid_reference("A+b_c/1"));
        assert!(is_valid_reference(&"A".repeat(35)));
        assert!(!is_valid_reference(&"A".repeat(36)));
        assert!(!is_valid_reference("F 2026"));
        assert!(!is_valid_reference("F.2026"));
        assert!(!is_valid_reference(""));

        assert_eq!(address_problem("111111118", Some("111 111 118")), None);
        assert_eq!(address_problem("111111118_FACT", Some("111111118")), None);
        assert!(address_problem("222222226", Some("111111118")).is_some());
        assert!(address_problem("111111118 FACT", Some("111111118")).is_some());
        // The directory's forms: SIREN, then _SIRET, _SIRET_CODEROUTAGE or _SUFFIXE.
        assert_eq!(
            address_problem("111111118_11111111800019_SERVICE", Some("111111118")),
            None
        );
        assert!(address_problem("1111111180", Some("111111118")).is_some());
        assert!(address_problem("111111118FACT", Some("111111118")).is_some());
        assert_eq!(address_problem("anything", None), None);
    }

    #[test]
    fn zeros_are_a_placeholder_not_a_siren() {
        assert!(!is_valid_siren("000000000"));
        assert!(!is_valid_siret("00000000000000"));
        assert_eq!(vat_number("000000000"), None);
    }

    #[test]
    fn a_french_vat_number_is_checked_key_and_siren() {
        assert_eq!(french_vat_problem("FR44111111118", Some("111111118")), None);
        assert_eq!(french_vat_problem("FR 44 111 111 118", None), None);
        assert_eq!(
            french_vat_problem("FR00111111118", Some("111111118")),
            Some("a une clé invalide")
        );
        assert_eq!(
            french_vat_problem("FR46222222226", Some("111111118")),
            Some("ne correspond pas au SIREN")
        );
        assert!(
            french_vat_problem("FR4473282932", None).is_some(),
            "ten characters"
        );
        assert_eq!(
            french_vat_problem("FRXA111111118", None),
            None,
            "a letter key"
        );
        assert_eq!(french_vat_problem("DE123456789", None), None, "foreign");
    }
}
