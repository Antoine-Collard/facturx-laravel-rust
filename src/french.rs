//! French rules that EN 16931 does not check.
//!
//! EN 16931 knows nothing of the SIREN, of how a French VAT number is built, or of the mentions
//! French law adds. These checks run on the EN 16931 model, so they apply to invoices this crate
//! issues and to invoices it receives alike.

use std::fmt;

use en16931::invoice::{DocumentKind, Party};
use en16931::{Identifier, Invoice};
use rust_decimal::Decimal;

use crate::identifiers::{
    ADDRESS_SCHEME, FRANCHISE_CODE, SIREN_SCHEME, SIRET_SCHEME, address_problem,
    french_vat_problem, is_valid_reference, is_valid_siren, is_valid_siret, normalize,
};
use crate::mentions::BAR;

/// Whose invoice is checked, which decides what is required and what the fix is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Origin {
    /// An invoice this application issues, to a business customer or not: the fix is in its
    /// configuration or its data.
    Issued {
        /// The customer is a business, which then must have a SIREN.
        business_customer: bool,
    },
    /// An invoice this application received: the fix is the sender's.
    Received,
}

/// One way an invoice falls short of French rules.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Issue {
    /// A stable identifier, such as `FR-SELLER-SIREN`.
    pub code: &'static str,
    /// What is wrong, in French.
    pub message: String,
    /// What to do about it, in French.
    pub hint: &'static str,
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

/// What to do about an issue: the fix in this application's data for an invoice it issues, a
/// corrected invoice from the sender for one it received.
fn hint(code: &str, origin: Origin) -> &'static str {
    if origin == Origin::Received {
        return "Demandez au fournisseur une facture corrigée.";
    }
    match code {
        "FR-SELLER-SIREN" => {
            "Corrigez FACTURX_SELLER_SIREN dans .env (9 chiffres), ou le champ siren du Seller."
        }
        "FR-SELLER-SIRET" => {
            "Corrigez FACTURX_SELLER_SIRET (14 chiffres, les 9 premiers sont le SIREN du vendeur), ou retirez-le."
        }
        "FR-SELLER-VAT" => {
            "Renseignez FACTURX_SELLER_VAT_NUMBER (FR, clé de 2 chiffres, SIREN ; identifiers::vat_number la calcule). Seul un vendeur en franchise ou exonéré qui ne facture aucune TVA peut s'en passer."
        }
        "FR-BUYER-SIREN" => {
            "Donnez au client un SIREN valide avec Customer::business(nom, siren, adresse), ou utilisez Customer::person pour un particulier."
        }
        "FR-BUYER-VAT" => "Corrigez customer.vat_number, ou retirez-le : il est facultatif.",
        "FR-NUMBER" => {
            "Numérotez avec des lettres, chiffres et + - _ / seulement, 35 caractères au plus et sans espace (F-2026-00042) : vérifiez FACTURX_PREFIX, FACTURX_CREDIT_NOTE_PREFIX, FACTURX_DEPOSIT_PREFIX, le numéro donné à la main et les numéros des factures corrigées ou d'acompte."
        }
        "FR-VAT-RATE" => {
            "Utilisez sur chaque ligne et chaque remise un taux de la liste du flux français : 0, 2,1, 5,5, 10, 20, 8,5, 13, 19,6, 20,6, 7, 1,05, 0,9, 1,75, 9,2 ou 9,6."
        }
        "FR-SELLER-ADDRESS" => {
            "Retirez FACTURX_SELLER_ELECTRONIC_ADDRESS pour utiliser le SIREN, ou donnez l'adresse inscrite à l'annuaire : le SIREN suivi de _ (SIREN_SIRET, SIREN_SUFFIXE…), 125 caractères au plus, avec seulement des lettres, chiffres et + - _ /."
        }
        "FR-BUYER-ADDRESS" => {
            "Donnez au client un SIREN valide avec Customer::business ; son adresse électronique est ce SIREN, ou Customer::electronic_address(..) si l'annuaire lui donne une autre adresse : son SIREN suivi de _ (SIREN_SIRET, SIREN_SUFFIXE…), avec seulement des lettres, chiffres et + - _ /, 125 caractères au plus."
        }
        "FR-DUE-DATE" => "Ajoutez .due(date), ou laissez FACTURX_PAYMENT_DAYS la fixer.",
        "FR-FRANCHISE" => "Mettez vat_rate à 0 sur chaque ligne, ou FACTURX_VAT_FRANCHISE=false.",
        "FR-CREDIT-NOTE" => {
            "Donnez la date de la facture corrigée : Invoice::credit_note(numéro, date, client, numéro_corrigé, date_corrigée), ou corrects.date en JSON."
        }
        "FR-DECIMALS" => "Arrondissez quantity à 4 décimales et unit_price à 6 décimales au plus.",
        "FR-DATE" => {
            "Donnez des dates entre 2000 et 2099 : facture, échéance (et FACTURX_PAYMENT_DAYS), vente ou prestation, factures corrigées ou d'acompte."
        }
        "FR-CURRENCY" => {
            "Pour une autre devise que l'euro, donnez .exchange_rate(taux), le dernier taux de la Banque centrale européenne le jour où la TVA est exigible : le paquet donne alors le total de TVA en euros (BT-6, BT-111)."
        }
        _ => "Corrigez la facture avant de la réémettre.",
    }
}

/// An issue whose hint is filled in by [`check`], once the origin is known.
fn issue(code: &'static str, message: impl Into<String>) -> Issue {
    Issue {
        code,
        message: message.into(),
        hint: "",
    }
}

/// Whether the invoice applies the VAT franchise of art. 293 B du CGI, by its VATEX code or by
/// the mention itself (BT-121 is optional).
#[must_use]
pub fn is_franchise(invoice: &Invoice) -> bool {
    invoice.vat_breakdown.iter().any(|v| {
        v.exemption_reason_code
            .as_ref()
            .is_some_and(|c| c.as_str() == FRANCHISE_CODE)
            || v.exemption_reason
                .as_ref()
                .is_some_and(|r| r.contains("293 B") || r.contains("L. 233-3"))
    })
}

/// The party's SIREN, from its legal registration identifier (BT-30 / BT-47).
///
/// Scheme `0002` carries a SIREN. Senders also put a SIRET there, under scheme `0009` or none;
/// its first nine digits are then the SIREN.
#[must_use]
pub fn registered_siren(party: &Party) -> Option<String> {
    let id = party.legal_registration.as_ref()?;
    let content = normalize(id.content());
    let digits = content.chars().all(|c| c.is_ascii_digit());
    match (id.scheme(), content.len()) {
        (Some(SIREN_SCHEME), _) => Some(content),
        (Some(SIRET_SCHEME) | None, 14) if digits => Some(content[..9].to_owned()),
        (None, 9) if digits => Some(content),
        _ => None,
    }
}

/// France and the overseas departments that have their own ISO 3166 code: Guadeloupe, Martinique,
/// French Guiana, Réunion, Mayotte.
pub(crate) const FRENCH_COUNTRIES: [&str; 6] = ["FR", "GP", "MQ", "GF", "RE", "YT"];

/// Where VAT applies, and with it the B2B e-invoicing flow: mainland France, Guadeloupe,
/// Martinique and Réunion. VAT does not apply in French Guiana and Mayotte (CGI, art. 294-1):
/// sales to businesses there are e-reported instead (the tax administration's fact sheet on the
/// overseas departments and collectivities, September 2025).
pub(crate) const E_INVOICING_COUNTRIES: [&str; 4] = ["FR", "GP", "MQ", "RE"];

pub(crate) fn is_french(party: &Party) -> bool {
    party
        .address
        .country
        .as_ref()
        .is_none_or(|c| FRENCH_COUNTRIES.contains(&c.as_str()))
}

fn sirets(party: &Party) -> impl Iterator<Item = &Identifier> {
    party
        .identifiers
        .iter()
        .filter(|id| id.scheme() == Some(SIRET_SCHEME))
}

fn check_seller(invoice: &Invoice, issues: &mut Vec<Issue>) {
    let seller = &invoice.seller;
    let siren = registered_siren(seller);
    match &siren {
        None => issues.push(issue(
            "FR-SELLER-SIREN",
            "Le SIREN du vendeur est absent (BT-30, schéma 0002).",
        )),
        Some(id) if !is_valid_siren(id) => issues.push(issue(
            "FR-SELLER-SIREN",
            format!("Le SIREN du vendeur « {id} » n'est pas valide (9 chiffres, clé de contrôle fausse)."),
        )),
        Some(_) => {}
    }

    for siret in sirets(seller) {
        let content = normalize(siret.content());
        let ours = siren
            .as_ref()
            .is_none_or(|s| content.starts_with(s.as_str()));
        if !is_valid_siret(&content) || !ours {
            issues.push(issue(
                "FR-SELLER-SIRET",
                format!(
                    "Le SIRET du vendeur « {} » n'est pas valide ou ne correspond pas à son SIREN.",
                    siret.content()
                ),
            ));
        }
    }

    // The seller's VAT number is a mandatory mention (CGI, ann. II, art. 242 nonies A) on an
    // invoice that charges VAT, and on a reverse charge, an intra-community supply or an export,
    // whose exemption rests on it.
    let needs_vat_number = invoice
        .vat_breakdown
        .iter()
        .any(|v| !v.tax_amount.is_zero() || ["AE", "K", "G"].contains(&v.category.as_str()));
    match &seller.vat_identifier {
        None if needs_vat_number => issues.push(issue(
            "FR-SELLER-VAT",
            "Le numéro de TVA intracommunautaire du vendeur est obligatoire sur une facture qui facture de la TVA, et sur une autoliquidation, une livraison intracommunautaire ou une exportation.",
        )),
        Some(vat) => {
            if let Some(problem) = french_vat_problem(vat, siren.as_deref()) {
                issues.push(issue(
                    "FR-SELLER-VAT",
                    format!("Le numéro de TVA du vendeur « {vat} » {problem}."),
                ));
            }
        }
        None => {}
    }
}

fn check_buyer(invoice: &Invoice, buyer_is_business: Option<bool>, issues: &mut Vec<Issue>) {
    let buyer = &invoice.buyer;
    let siren = registered_siren(buyer);
    match (&siren, buyer_is_business) {
        (None, Some(true)) => issues.push(issue(
            "FR-BUYER-SIREN",
            "Le SIREN du client est une mention obligatoire lorsque le client est une entreprise.",
        )),
        (Some(id), _) if !is_valid_siren(id) => issues.push(issue(
            "FR-BUYER-SIREN",
            format!("Le SIREN du client « {id} » n'est pas valide."),
        )),
        _ => {}
    }

    if let Some(vat) = &buyer.vat_identifier
        && let Some(problem) = french_vat_problem(vat, siren.as_deref())
    {
        issues.push(issue(
            "FR-BUYER-VAT",
            format!("Le numéro de TVA du client « {vat} » {problem}."),
        ));
    }
}

/// The VAT rates of the French flow (BR-FR-16), in percent, without trailing zeros.
const VAT_RATES: [&str; 15] = [
    "0", "10", "13", "20", "8.5", "19.6", "2.1", "5.5", "7", "20.6", "1.05", "0.9", "1.75", "9.2",
    "9.6",
];

/// The document types of self-billing, where the buyer issues the invoice (BR-FR-21, BR-FR-22).
const SELF_BILLING: [&str; 7] = ["389", "501", "500", "471", "473", "261", "502"];

/// The treatment the document declares in its BAR note (BR-FR-20), when it has one.
fn treatment(invoice: &Invoice) -> Option<&str> {
    invoice
        .notes
        .iter()
        .find(|n| n.subject_code.as_ref().is_some_and(|c| c.as_str() == BAR))
        .and_then(|n| n.note.as_deref())
        .map(str::trim)
}

fn check_numbers(invoice: &Invoice, issues: &mut Vec<Issue>) {
    let preceding = invoice
        .preceding_invoices
        .iter()
        .map(|p| ("La facture référencée", p.reference.as_str()));
    let own = invoice
        .number
        .as_deref()
        .map(|n| ("Le numéro de facture", n));
    for (what, value) in own.into_iter().chain(preceding) {
        if !is_valid_reference(value) {
            issues.push(issue(
                "FR-NUMBER",
                format!(
                    "{what} « {value} » doit avoir 35 caractères au plus, faits de lettres, chiffres et + - _ / (pas d'espace)."
                ),
            ));
        }
    }
}

fn check_vat_rates(invoice: &Invoice, issues: &mut Vec<Issue>) {
    let rates = invoice
        .lines
        .iter()
        .map(|l| l.vat.rate)
        .chain(invoice.allowances.iter().map(|a| a.vat.rate))
        .chain(invoice.charges.iter().map(|c| c.vat.rate))
        .chain(invoice.vat_breakdown.iter().map(|v| v.rate))
        .flatten()
        .map(en16931::Percentage::into_decimal);
    let mut wrong: Vec<Decimal> = Vec::new();
    for rate in rates {
        let allowed = VAT_RATES.contains(&rate.normalize().to_string().as_str());
        if !allowed && !wrong.contains(&rate) {
            wrong.push(rate);
        }
    }
    if !wrong.is_empty() {
        let list = wrong
            .iter()
            .map(|r| format!("{} %", r.normalize()))
            .collect::<Vec<_>>()
            .join(", ");
        issues.push(issue(
            "FR-VAT-RATE",
            format!(
                "Taux de TVA hors de la liste du flux français : {list} (0, 10, 13, 20, 8,5, 19,6, 2,1, 5,5, 7, 20,6, 1,05, 0,9, 1,75, 9,2 ou 9,6)."
            ),
        ));
    }
}

/// The electronic addresses (BT-34, BT-49), which the French flow routes the invoice by. `ours` is
/// whether the invoice is one this application issues, where both are always expected; a received
/// invoice is held to them only when it declares itself B2B.
fn check_addresses(invoice: &Invoice, b2b: bool, ours: bool, issues: &mut Vec<Issue>) {
    let self_billing = invoice
        .type_code
        .as_ref()
        .is_some_and(|c| SELF_BILLING.contains(&c.as_str()));

    let seller = &invoice.seller;
    if ours || (is_french(seller) && b2b) {
        let siren = registered_siren(seller);
        match &seller.electronic_address {
            None => issues.push(issue(
                "FR-SELLER-ADDRESS",
                "L'adresse électronique du vendeur est absente (BT-34, obligatoire).",
            )),
            Some(id) if id.scheme() == Some(ADDRESS_SCHEME) => {
                if let Some(problem) = address_problem(id.content(), siren.as_deref()) {
                    issues.push(issue(
                        "FR-SELLER-ADDRESS",
                        format!(
                            "L'adresse électronique du vendeur « {} » {problem}.",
                            id.content()
                        ),
                    ));
                }
            }
            Some(id) if b2b && self_billing => issues.push(issue(
                "FR-SELLER-ADDRESS",
                format!(
                    "L'adresse électronique du vendeur « {} » doit être de schéma 0225 sur une autofacture B2B.",
                    id.content()
                ),
            )),
            Some(_) => {}
        }
    }

    let buyer = &invoice.buyer;
    let siren = registered_siren(buyer);
    match &buyer.electronic_address {
        // Without a SIREN, FR-BUYER-SIREN already says what to fix: the address follows from it.
        None if b2b && siren.is_some() => issues.push(issue(
            "FR-BUYER-ADDRESS",
            "L'adresse électronique du client est absente (BT-49, obligatoire en B2B).",
        )),
        Some(id) if id.scheme() == Some(ADDRESS_SCHEME) => {
            let expected = (b2b && !self_billing).then_some(siren.as_deref()).flatten();
            if let Some(problem) = address_problem(id.content(), expected) {
                issues.push(issue(
                    "FR-BUYER-ADDRESS",
                    format!(
                        "L'adresse électronique du client « {} » {problem}.",
                        id.content()
                    ),
                ));
            }
        }
        Some(id) if b2b && !self_billing => issues.push(issue(
            "FR-BUYER-ADDRESS",
            format!(
                "L'adresse électronique du client « {} » doit être de schéma 0225 et être son SIREN, ou son SIREN suivi de _, en B2B.",
                id.content()
            ),
        )),
        _ => {}
    }
}

/// The longest electronic address the French flow accepts (BR-FR-25).
const MAX_ADDRESS_LENGTH: usize = 125;

fn check_address_lengths(invoice: &Invoice, issues: &mut Vec<Issue>) {
    let parties = [
        ("FR-SELLER-ADDRESS", "du vendeur", &invoice.seller),
        ("FR-BUYER-ADDRESS", "du client", &invoice.buyer),
    ];
    for (code, whose, party) in parties {
        if let Some(id) = &party.electronic_address
            && id.content().chars().count() > MAX_ADDRESS_LENGTH
        {
            issues.push(issue(
                code,
                format!("L'adresse électronique {whose} dépasse {MAX_ADDRESS_LENGTH} caractères."),
            ));
        }
    }
}

/// The document types of credit notes, which must cite the invoice they correct (BR-FR-CO-05).
const CREDIT_NOTES: [&str; 5] = ["261", "381", "396", "502", "503"];

/// A credit note cites, at document level, an earlier invoice and its date (BR-FR-CO-05). The rule
/// also accepts a reference on every line, which the EN 16931 profile cannot carry, so it is held
/// only against invoices this application issues.
fn check_credit_note(invoice: &Invoice, issues: &mut Vec<Issue>) {
    let credit_note = invoice
        .type_code
        .as_ref()
        .is_some_and(|c| CREDIT_NOTES.contains(&c.as_str()));
    let dated = invoice
        .preceding_invoices
        .iter()
        .any(|p| p.issue_date.is_some());
    if credit_note && !dated {
        issues.push(issue(
            "FR-CREDIT-NOTE",
            "L'avoir doit citer la facture qu'il corrige avec sa date (BT-25 et BT-26).",
        ));
    }
}

/// Quantities have 4 decimals at most (BR-FR-DEC-02) and net prices 6 (BR-FR-DEC-03); quantities,
/// prices and line amounts are written in 19 characters at most, the sign included and the point
/// not (BR-FR-DEC-01 to 03).
///
/// The rules count the decimals as written: `3.00000` has five, though it is 3. A received invoice
/// keeps them as written; the XML of an issued one writes its quantities and prices normalized.
fn check_decimals(invoice: &Invoice, ours: bool, issues: &mut Vec<Issue>) {
    let characters = |value: rust_decimal::Decimal| value.mantissa().to_string().len();
    let as_written = |value: rust_decimal::Decimal| if ours { value.normalize() } else { value };
    for (index, line) in invoice.lines.iter().enumerate() {
        let quantity = as_written(line.quantity.into_decimal());
        let price = as_written(line.price.net_price.into_decimal());
        let amount = line.net_amount.into_decimal();
        if quantity.scale() > 4
            || price.scale() > 6
            || characters(quantity) > 19
            || characters(price) > 19
            || characters(amount) > 19
        {
            issues.push(issue(
                "FR-DECIMALS",
                format!(
                    "Ligne {} : la quantité ({quantity}) a plus de 4 décimales ou le prix unitaire ({price}) plus de 6, ou la quantité, le prix ou le montant ({amount}) s'écrit en plus de 19 caractères.",
                    index + 1
                ),
            ));
        }
    }
}

/// Every date the document carries falls between 2000 and 2099 (BR-FR-03): the invoice, tax point,
/// due and delivery dates, and the dates of the invoices it refers to.
fn check_dates(invoice: &Invoice, issues: &mut Vec<Issue>) {
    let mut dates = vec![
        ("de la facture", invoice.issue_date),
        ("d'exigibilité de la TVA", invoice.vat_point_date),
        ("d'échéance", invoice.due_date),
        (
            "de livraison ou de prestation",
            invoice.delivery.as_ref().and_then(|d| d.date),
        ),
        (
            "de début de période",
            invoice.invoicing_period.as_ref().and_then(|p| p.start),
        ),
        (
            "de fin de période",
            invoice.invoicing_period.as_ref().and_then(|p| p.end),
        ),
    ];
    dates.extend(
        invoice
            .preceding_invoices
            .iter()
            .map(|p| ("de la facture citée", p.issue_date)),
    );
    for (what, date) in dates {
        if let Some(date) = date
            && !(2000..=2099).contains(&date.year())
        {
            issues.push(issue(
                "FR-DATE",
                format!(
                    "L'année de la date {what} ({}) doit être entre 2000 et 2099.",
                    date.year()
                ),
            ));
        }
    }
}

/// An invoice in another currency than the euro also gives its VAT total in euros (BR-FR-CO-12).
fn check_currency(invoice: &Invoice, issues: &mut Vec<Issue>) {
    let is_euro = |code: Option<&en16931::invoice::Code>| code.is_some_and(|c| c.as_str() == "EUR");
    if invoice.currency.is_none() || is_euro(invoice.currency.as_ref()) {
        return;
    }
    if !is_euro(invoice.vat_accounting_currency.as_ref())
        || invoice.totals.vat_total_accounting.is_none()
    {
        issues.push(issue(
            "FR-CURRENCY",
            "Une facture dans une autre devise que l'euro doit donner sa devise de comptabilité EUR (BT-6) et son total de TVA en euros (BT-111).",
        ));
    }
}

/// Checks the French rules on an invoice this application issues or one it received.
///
/// A received invoice is held to the rules of the B2B flow (the buyer's SIREN, the electronic
/// addresses) only when its `BAR` note declares it B2B. Each issue carries what to do about it,
/// for the application or for the sender.
#[must_use]
pub fn check(invoice: &Invoice, origin: Origin) -> Vec<Issue> {
    let mut issues = Vec::new();
    let b2b = treatment(invoice) == Some("B2B");
    let (ours, buyer_is_business) = match origin {
        Origin::Issued { business_customer } => (true, Some(business_customer)),
        Origin::Received => (false, b2b.then_some(true)),
    };

    // What this package issues goes into the French flow, whatever country the seller gives; a
    // received invoice is held to these rules when it comes from France.
    if ours || is_french(&invoice.seller) {
        check_seller(invoice, &mut issues);
        check_numbers(invoice, &mut issues);
        check_vat_rates(invoice, &mut issues);
        check_decimals(invoice, ours, &mut issues);
        check_dates(invoice, &mut issues);
        check_currency(invoice, &mut issues);
        check_address_lengths(invoice, &mut issues);
        if ours {
            check_credit_note(invoice, &mut issues);
        }

        // Only what is still owed has a due date: not a credit note, nor an invoice already paid.
        if invoice.kind == DocumentKind::Invoice
            && !invoice.totals.due.is_zero()
            && invoice.due_date.is_none()
            && invoice.payment_terms.is_none()
        {
            issues.push(issue(
                "FR-DUE-DATE",
                "La date d'échéance du paiement est obligatoire.",
            ));
        }
    }
    if is_french(&invoice.buyer) {
        check_buyer(invoice, buyer_is_business, &mut issues);
    }
    check_addresses(invoice, b2b, ours, &mut issues);

    if is_franchise(invoice)
        && invoice
            .vat_breakdown
            .iter()
            .any(|v| !v.tax_amount.is_zero())
    {
        issues.push(issue(
            "FR-FRANCHISE",
            "Une facture en franchise en base ne peut pas facturer de TVA.",
        ));
    }

    for found in &mut issues {
        found.hint = hint(found.code, origin);
    }
    issues
}

#[cfg(test)]
mod tests {
    use en16931::invoice::Code;
    use rust_decimal::dec;

    use super::*;
    use crate::model::{Address, Customer, Line, Seller, Settings};
    use crate::service::FacturX;

    /// A valid French invoice between two French businesses, as the service maps it.
    fn model() -> Invoice {
        let seller = Seller {
            name: "Atelier Exemple SAS".to_owned(),
            siren: "111111118".to_owned(),
            siret: Some("11111111800019".to_owned()),
            vat_number: Some("FR44111111118".to_owned()),
            address: Address::new("12 rue des Lilas", "69003", "Lyon"),
            ..Seller::default()
        };
        let customer = Customer::business(
            "Globex SAS",
            "222222226",
            Address::new("5 avenue des Tilleuls", "75011", "Paris"),
        )
        .vat_number("FR46222222226");
        let invoice =
            crate::model::Invoice::new("F-1", en16931::Date::new(2026, 12, 2).unwrap(), customer)
                .nature(crate::model::Nature::Services)
                .line(Line::new("Conseil", dec!(1), dec!(100), dec!(20)));
        FacturX::new(seller, Settings::default())
            .prepare(&invoice)
            .unwrap()
            .invoice()
            .clone()
    }

    /// The codes found, on an invoice issued to a business (`Some(true)`) or a person
    /// (`Some(false)`), or received (`None`).
    fn codes(invoice: &Invoice, buyer_is_business: Option<bool>) -> Vec<&'static str> {
        let origin = buyer_is_business.map_or(Origin::Received, |business_customer| {
            Origin::Issued { business_customer }
        });
        check(invoice, origin)
            .iter()
            .map(|issue| issue.code)
            .collect()
    }

    #[test]
    fn a_valid_invoice_has_no_finding() {
        assert_eq!(codes(&model(), Some(true)), Vec::<&str>::new());
    }

    #[test]
    fn vat_number_due_date_and_currency_follow_what_the_invoice_asks() {
        type Case = (&'static str, fn(&mut Invoice), &'static [&'static str]);
        let cases: [Case; 3] = [
            (
                "no seller VAT number on an invoice that charges VAT",
                |m| m.seller.vat_identifier = None,
                &["FR-SELLER-VAT"],
            ),
            (
                "an invoice already paid needs no due date",
                |m| {
                    m.due_date = None;
                    m.payment_terms = None;
                    m.totals.due = en16931::InvoiceAmount::ZERO;
                },
                &[],
            ),
            (
                "another currency without its VAT total in euros",
                |m| m.currency = Some(Code::new("USD")),
                &["FR-CURRENCY"],
            ),
        ];

        for (name, mutate, expected) in cases {
            let mut invoice = model();
            mutate(&mut invoice);
            assert_eq!(codes(&invoice, Some(true)), expected, "{name}");
        }
    }

    #[test]
    fn each_rule_names_what_it_found() {
        type Case = (&'static str, fn(&mut Invoice), &'static [&'static str]);
        let cases: [Case; 10] = [
            (
                "SIRET of another SIREN",
                |m| {
                    m.seller.identifiers =
                        vec![Identifier::schemed("22222222600011", SIRET_SCHEME)];
                },
                &["FR-SELLER-SIRET"],
            ),
            (
                "invalid SIRET",
                |m| {
                    m.seller.identifiers =
                        vec![Identifier::schemed("11111111800075", SIRET_SCHEME)];
                },
                &["FR-SELLER-SIRET"],
            ),
            (
                "seller VAT of another company",
                |m| {
                    m.seller.vat_identifier = Some("FR46222222226".to_owned());
                },
                &["FR-SELLER-VAT"],
            ),
            (
                "buyer VAT of another company",
                |m| {
                    m.buyer.vat_identifier = Some("FR44111111118".to_owned());
                },
                &["FR-BUYER-VAT"],
            ),
            (
                "buyer without SIREN",
                |m| m.buyer.legal_registration = None,
                &["FR-BUYER-SIREN"],
            ),
            (
                "no due date and no payment terms",
                |m| {
                    m.due_date = None;
                    m.payment_terms = None;
                },
                &["FR-DUE-DATE"],
            ),
            (
                "a credit note has no due date",
                |m| {
                    m.kind = DocumentKind::CreditNote;
                    m.due_date = None;
                    m.payment_terms = None;
                },
                &[],
            ),
            (
                "a seller abroad issuing through this package is checked all the same",
                |m| {
                    m.seller.address.country = Some(Code::new("DE"));
                    m.seller.legal_registration = None;
                    m.seller.vat_identifier = Some("DE123456789".to_owned());
                },
                &["FR-SELLER-SIREN"],
            ),
            (
                "foreign buyer is not checked",
                |m| {
                    m.buyer.address.country = Some(Code::new("DE"));
                    m.buyer.legal_registration = None;
                },
                &[],
            ),
            (
                "foreign VAT number is not checked",
                |m| {
                    m.buyer.vat_identifier = Some("DE123456789".to_owned());
                },
                &[],
            ),
        ];

        for (name, mutate, expected) in cases {
            let mut invoice = model();
            mutate(&mut invoice);
            assert_eq!(codes(&invoice, Some(true)), expected, "{name}");
        }
    }

    #[test]
    fn the_buyer_siren_is_required_only_when_the_buyer_is_known_to_be_a_business() {
        let mut invoice = model();
        invoice.buyer.legal_registration = None;

        assert_eq!(codes(&invoice, Some(true)), ["FR-BUYER-SIREN"]);
        assert_eq!(codes(&invoice, Some(false)), Vec::<&str>::new());
        // Unknown, and not declared B2B: not required.
        invoice.notes.retain(|n| n.subject_code.is_none());
        assert_eq!(codes(&invoice, None), Vec::<&str>::new());
    }

    #[test]
    fn a_received_invoice_declaring_b2b_is_held_to_the_buyer_siren_and_addresses() {
        let mut invoice = model();
        invoice.buyer.legal_registration = None;
        invoice.buyer.electronic_address = None;
        invoice.seller.electronic_address = None;

        // Without a SIREN the missing buyer address is not reported twice: it follows from the SIREN.
        assert_eq!(
            codes(&invoice, None),
            ["FR-BUYER-SIREN", "FR-SELLER-ADDRESS"]
        );
        invoice.buyer.legal_registration = Some(Identifier::schemed("222222226", "0002"));
        assert_eq!(
            codes(&invoice, None),
            ["FR-SELLER-ADDRESS", "FR-BUYER-ADDRESS"]
        );

        // Without the BAR note, a received invoice is not in the B2B flow.
        invoice.notes.retain(|n| n.subject_code.is_none());
        assert_eq!(codes(&invoice, None), Vec::<&str>::new());
    }

    #[test]
    fn the_address_rules_follow_the_siren_and_the_format() {
        type Case = (&'static str, fn(&mut Invoice), &'static [&'static str]);
        let cases: [Case; 8] = [
            (
                "seller address of another SIREN",
                |m| m.seller.electronic_address = Some(Identifier::schemed("222222226", "0225")),
                &["FR-SELLER-ADDRESS"],
            ),
            (
                "seller address with a space",
                |m| {
                    m.seller.electronic_address =
                        Some(Identifier::schemed("111111118 FACT", "0225"));
                },
                &["FR-SELLER-ADDRESS"],
            ),
            (
                "seller address with a suffix",
                |m| {
                    m.seller.electronic_address =
                        Some(Identifier::schemed("111111118_FACTURES", "0225"));
                },
                &[],
            ),
            (
                "buyer address of another SIREN",
                |m| m.buyer.electronic_address = Some(Identifier::schemed("111111118", "0225")),
                &["FR-BUYER-ADDRESS"],
            ),
            (
                "buyer e-mail instead of 0225 in B2B",
                |m| m.buyer.electronic_address = Some(Identifier::email("a@globex.fr")),
                &["FR-BUYER-ADDRESS"],
            ),
            (
                "buyer address absent in B2B",
                |m| m.buyer.electronic_address = None,
                &["FR-BUYER-ADDRESS"],
            ),
            (
                "self-billing seller must be 0225",
                |m| {
                    m.type_code = Some(Code::new("389"));
                    m.seller.electronic_address = Some(Identifier::email("a@atelier.fr"));
                },
                &["FR-SELLER-ADDRESS"],
            ),
            (
                "a seller abroad issuing through this package is checked all the same",
                |m| {
                    m.seller.address.country = Some(Code::new("DE"));
                    m.seller.legal_registration = None;
                    m.seller.vat_identifier = None;
                    m.seller.electronic_address = None;
                },
                &["FR-SELLER-SIREN", "FR-SELLER-VAT", "FR-SELLER-ADDRESS"],
            ),
        ];

        for (name, mutate, expected) in cases {
            let mut invoice = model();
            mutate(&mut invoice);
            assert_eq!(codes(&invoice, Some(true)), expected, "{name}");
        }
    }

    #[test]
    fn a_received_invoice_from_a_seller_abroad_is_not_held_to_the_french_rules() {
        let mut invoice = model();
        invoice.seller.address.country = Some(Code::new("DE"));
        invoice.seller.legal_registration = None;
        invoice.seller.vat_identifier = None;
        invoice.seller.electronic_address = None;

        assert_eq!(codes(&invoice, None), Vec::<&str>::new());
    }

    #[test]
    fn numbers_and_references_are_checked_for_a_french_seller_only() {
        let mut invoice = model();
        invoice.number = Some("F 2026 1".to_owned());
        invoice.preceding_invoices = vec![
            en16931::invoice::PrecedingInvoice {
                reference: en16931::DocumentReference::new("A".repeat(36)),
                issue_date: None,
            },
            en16931::invoice::PrecedingInvoice {
                reference: en16931::DocumentReference::new("F-2026-00001"),
                issue_date: None,
            },
        ];
        assert_eq!(codes(&invoice, None), ["FR-NUMBER", "FR-NUMBER"]);

        invoice.seller.address.country = Some(Code::new("DE"));
        assert_eq!(codes(&invoice, None), Vec::<&str>::new());
    }

    #[test]
    fn vat_rates_must_be_in_the_french_list() {
        let mut invoice = model();
        invoice.lines[0].vat.rate = Some(en16931::Percentage::new(dec!(5.50)));
        assert_eq!(codes(&invoice, None), Vec::<&str>::new(), "trailing zero");

        invoice.lines[0].vat.rate = Some(en16931::Percentage::new(dec!(21)));
        assert_eq!(codes(&invoice, None), ["FR-VAT-RATE"]);

        invoice.seller.address.country = Some(Code::new("DE"));
        assert_eq!(codes(&invoice, None), Vec::<&str>::new());
    }

    #[test]
    fn a_siret_is_read_as_a_siren_under_scheme_0009_or_none() {
        let party = |id: Identifier| Party {
            legal_registration: Some(id),
            ..Party::default()
        };

        let cases = [
            (
                Identifier::schemed("222222226", SIREN_SCHEME),
                Some("222222226"),
            ),
            (
                Identifier::schemed("22222222600011", SIRET_SCHEME),
                Some("222222226"),
            ),
            (Identifier::new("22222222600011"), Some("222222226")),
            (Identifier::new("222 222 226"), Some("222222226")),
            (Identifier::new("12345"), None),
            (Identifier::schemed("22222222600011", "0088"), None),
        ];
        for (id, expected) in cases {
            let label = format!("{id:?}");
            assert_eq!(registered_siren(&party(id)).as_deref(), expected, "{label}");
        }
    }
}
