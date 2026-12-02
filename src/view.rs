//! The data a PDF template renders: every value is already formatted the French way, and absent
//! values are empty.
//!
//! Amounts and VAT come from the reconciled EN 16931 invoice, the same one embedded as XML, so
//! what the customer reads and what their software imports cannot disagree.
#![allow(
    missing_docs,
    reason = "plain formatted fields, named for what they print"
)]

use rust_decimal::Decimal;
use serde::Serialize;

use crate::format::{french_date, french_number, money, percent};
use crate::identifiers::group_digits;
use crate::mentions::Mention;
use crate::model::{Address, Invoice, Line, Seller};

#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct View {
    /// `Facture`, `Avoir` or `Facture d'acompte`.
    pub title: String,
    pub number: String,
    /// `dd/mm/yyyy`.
    pub date: String,
    /// `dd/mm/yyyy`. On an invoice paid in full, the date it was paid.
    pub due_date: String,
    /// Nothing is left to pay: `due_date` is the date of payment.
    pub paid_in_full: bool,
    pub seller: PartyView,
    pub customer: PartyView,
    /// Address lines, when it differs from the billing address.
    pub delivery: Vec<String>,
    /// The date of the sale or of the service, `dd/mm/yyyy`; always set.
    pub delivery_date: String,
    /// What that date is: `Livraison`, `Prestation` or `Livraison / prestation`.
    pub delivery_label: String,
    pub purchase_order: String,
    /// On a credit note, the invoice it corrects.
    pub corrects: String,
    pub lines: Vec<LineView>,
    /// One row per rate.
    pub vat: Vec<VatView>,
    pub totals: TotalsView,
    /// Terms, IBAN, BIC.
    pub payment: Vec<String>,
    /// Legal mentions.
    pub mentions: Vec<String>,
    pub notes: Vec<String>,
}

/// A seller or customer.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct PartyView {
    pub name: String,
    pub address: Vec<String>,
    /// SIREN, SIRET, VAT number.
    pub ids: Vec<String>,
    /// E-mail and phone.
    pub contact: Vec<String>,
    /// The seller's legal line, printed in the footer.
    pub legal: String,
}

#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct LineView {
    pub description: String,
    /// With its unit.
    pub quantity: String,
    pub unit_price: String,
    pub vat_rate: String,
    /// Discount taken off.
    pub total: String,
    /// As printed under the line.
    pub discount: String,
}

/// A labelled amount in the totals: a discount, a deposit, a payment.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct AmountView {
    pub label: String,
    /// Signed as it is applied.
    pub amount: String,
}

#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct VatView {
    /// The rate, or the exemption.
    pub rate: String,
    pub base: String,
    pub amount: String,
}

#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct TotalsView {
    /// Before VAT and document discounts.
    pub lines: String,
    /// One per VAT rate they apply to.
    pub discounts: Vec<AmountView>,
    /// Before VAT.
    pub net: String,
    pub vat: String,
    pub gross: String,
    /// In all; empty when nothing was.
    pub paid: String,
    /// Deposit by deposit.
    pub deductions: Vec<AmountView>,
    pub due: String,
    /// `Net à payer`, or `Montant de l'avoir` on a credit note.
    pub due_label: String,
}

fn unit_label(code: &str) -> &str {
    match code {
        "C62" | "H87" | "EA" => "",
        "HUR" => "h",
        "DAY" => "j",
        "WEE" => "sem.",
        "MON" => "mois",
        "ANN" => "an",
        "KGM" => "kg",
        "MTR" => "m",
        "MTK" => "m²",
        "LTR" => "L",
        other => other,
    }
}

/// Another invoice, as the document names it: `F-2026-00042 du 02/12/2026`.
fn reference(number: &str, date: Option<en16931::Date>) -> String {
    match date {
        Some(date) => format!("{number} du {}", french_date(date)),
        None => number.to_owned(),
    }
}

fn rate_of(vat: &en16931::invoice::LineVat) -> Decimal {
    vat.rate
        .map_or(Decimal::ZERO, en16931::Percentage::into_decimal)
}

fn seller_view(seller: &Seller) -> PartyView {
    let siren = format!("SIREN {}", group_digits(&seller.siren));
    let vat = seller.vat_number.as_ref().map(|v| format!("TVA {v}"));

    let mut ids = vec![siren.clone()];
    ids.extend(
        seller
            .siret
            .as_ref()
            .map(|siret| format!("SIRET {}", group_digits(siret))),
    );
    ids.extend(vat.clone());

    let mut legal = vec![seller.name.clone()];
    legal.extend(seller.legal_form.clone());
    legal.push(siren);
    legal.extend(vat);

    PartyView {
        name: seller.name.clone(),
        address: seller.address.lines(),
        ids,
        contact: seller
            .email
            .iter()
            .chain(seller.phone.iter())
            .cloned()
            .collect(),
        legal: legal.join(" · "),
    }
}

fn customer_view(invoice: &Invoice) -> PartyView {
    let customer = &invoice.customer;
    let mut ids = Vec::new();
    if let Some(siren) = &customer.siren {
        ids.push(format!("SIREN {}", group_digits(siren)));
    }
    if let Some(vat) = &customer.vat_number {
        ids.push(format!("TVA {vat}"));
    }
    PartyView {
        name: customer.name.clone(),
        address: customer.address.lines(),
        ids,
        contact: customer.email.iter().cloned().collect(),
        legal: String::new(),
    }
}

/// Payment terms, then the account to pay to and the reference to quote.
fn payment(seller: &Seller, invoice: &Invoice, model: &en16931::Invoice) -> Vec<String> {
    let mut payment: Vec<String> = model.payment_terms.iter().cloned().collect();
    if let Some(iban) = seller.iban.as_ref().filter(|_| model.payment.is_some()) {
        payment.push(format!("IBAN {iban}"));
        payment.extend(seller.bic.as_ref().map(|bic| format!("BIC {bic}")));
        payment.push(format!("Référence à rappeler : {}", invoice.number));
    }
    payment
}

/// `Remise fidélité 10 % : −45,00 €`, from the allowance carried in the XML.
fn line_discount(line: &Line, modelled: &en16931::InvoiceLine, currency: &str) -> String {
    let (Some(discount), Some(allowance)) = (&line.discount, modelled.allowances.first()) else {
        return String::new();
    };
    let rate = discount
        .percent
        .map(|p| format!(" {}", percent(p)))
        .unwrap_or_default();
    format!(
        "{}{rate} : −{}",
        discount.reason,
        money(allowance.amount.into_decimal(), currency)
    )
}

fn line_views(invoice: &Invoice, model: &en16931::Invoice) -> Vec<LineView> {
    let currency = invoice.currency.as_str();
    invoice
        .lines
        .iter()
        .zip(&model.lines)
        .map(|(line, modelled)| {
            let unit = unit_label(&line.unit);
            let quantity = french_number(line.quantity, 0);
            LineView {
                description: line.description.clone(),
                quantity: if unit.is_empty() {
                    quantity
                } else {
                    format!("{quantity}\u{a0}{unit}")
                },
                unit_price: money(line.unit_price, currency),
                vat_rate: percent(rate_of(&modelled.vat)),
                total: money(modelled.net_amount.into_decimal(), currency),
                discount: line_discount(line, modelled, currency),
            }
        })
        .collect()
}

fn vat_views(invoice: &Invoice, model: &en16931::Invoice) -> Vec<VatView> {
    let currency = invoice.currency.as_str();
    model
        .vat_breakdown
        .iter()
        .map(|row| VatView {
            rate: match (row.category.as_str(), row.rate) {
                ("S" | "Z", Some(rate)) => percent(rate.into_decimal()),
                ("AE", _) => "Autoliquidation".to_owned(),
                _ => "Exonéré".to_owned(),
            },
            base: money(row.taxable_amount.into_decimal(), currency),
            amount: money(row.tax_amount.into_decimal(), currency),
        })
        .collect()
}

/// The totals, with the discounts and the deposits between them.
fn totals_view(invoice: &Invoice, model: &en16931::Invoice) -> TotalsView {
    let currency = invoice.currency.as_str();
    let totals = &model.totals;
    let several_rates = model
        .allowances
        .iter()
        .any(|a| a.vat != model.allowances[0].vat);
    let discounts = model
        .allowances
        .iter()
        .map(|a| {
            let mut label = a.reason.clone().unwrap_or_else(|| "Remise".to_owned());
            if let Some(p) = a.percentage {
                label = format!("{label} {}", percent(p.into_decimal()));
            }
            if several_rates {
                label = format!("{label} (TVA {})", percent(rate_of(&a.vat)));
            }
            AmountView {
                label,
                amount: format!("−{}", money(a.amount.into_decimal(), currency)),
            }
        })
        .collect();

    let mut deductions: Vec<AmountView> = invoice
        .deposits
        .iter()
        .map(|d| AmountView {
            label: format!("Acompte {}", reference(&d.number, d.date)),
            amount: format!("−{}", money(d.amount, currency)),
        })
        .collect();
    if let Some(paid) = invoice.paid {
        deductions.push(AmountView {
            label: "Déjà réglé".to_owned(),
            amount: format!("−{}", money(paid, currency)),
        });
    }

    TotalsView {
        lines: money(totals.line_total.into_decimal(), currency),
        discounts,
        net: money(totals.taxable_total.into_decimal(), currency),
        vat: money(
            totals
                .vat_total
                .map_or(Decimal::ZERO, en16931::InvoiceAmount::into_decimal),
            currency,
        ),
        gross: money(totals.gross_total.into_decimal(), currency),
        paid: totals
            .paid
            .map(|p| money(p.into_decimal(), currency))
            .unwrap_or_default(),
        deductions,
        due: money(totals.due.into_decimal(), currency),
        due_label: if invoice.is_credit_note() {
            "Montant de l'avoir"
        } else {
            "Net à payer"
        }
        .to_owned(),
    }
}

/// Builds the view of an invoice from its reconciled EN 16931 model.
pub(crate) fn build(
    seller: &Seller,
    invoice: &Invoice,
    model: &en16931::Invoice,
    mentions: &[Mention],
) -> View {
    let delivery = invoice.delivery.as_ref();

    View {
        title: invoice.kind.title().to_owned(),
        number: invoice.number.clone(),
        date: french_date(invoice.issue_date),
        due_date: model.due_date.map(french_date).unwrap_or_default(),
        paid_in_full: !invoice.is_credit_note() && model.totals.due.is_zero(),
        seller: seller_view(seller),
        customer: customer_view(invoice),
        delivery: delivery
            .and_then(|d| d.address.as_ref())
            .map(Address::lines)
            .unwrap_or_default(),
        delivery_date: french_date(crate::mapping::delivery_date(invoice)),
        delivery_label: invoice.nature.date_label().to_owned(),
        purchase_order: invoice.purchase_order.clone().unwrap_or_default(),
        corrects: invoice
            .corrects
            .as_ref()
            .map(|c| reference(&c.number, c.date))
            .unwrap_or_default(),
        lines: line_views(invoice, model),
        vat: vat_views(invoice, model),
        totals: totals_view(invoice, model),
        payment: payment(seller, invoice, model),
        mentions: mentions
            .iter()
            .filter(|m| m.subject != Some(crate::mentions::BAR))
            .map(|m| m.text.clone())
            .collect(),
        notes: invoice.notes.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_with_no_label_print_nothing_and_unknown_ones_pass_through() {
        for code in ["C62", "H87", "EA"] {
            assert_eq!(unit_label(code), "", "{code}");
        }
        assert_eq!(unit_label("HUR"), "h");
        assert_eq!(unit_label("DAY"), "j");
        assert_eq!(unit_label("MTK"), "m²");
        assert_eq!(unit_label("XBX"), "XBX");
    }
}
