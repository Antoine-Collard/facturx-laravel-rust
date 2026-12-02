//! From [`crate::Invoice`] to the EN 16931 model.

use std::fmt;

use en16931::invoice::{
    Code, Delivery, DocumentAllowanceCharge, LineAllowanceCharge, LineVat, Party,
    PaymentInstructions, PostalAddress, PrecedingInvoice, PriceDetails,
};
use en16931::reconcile::Reconciler;
use en16931::validation::rules::xrechnung::is_valid_iban;
use en16931::{
    Date, DocumentReference, Identifier, InvoiceAmount, InvoiceLine, InvoiceNote, Percentage,
    Quantity, UnitPriceAmount, profiles,
};
use rust_decimal::Decimal;

use crate::error::Error;
use crate::format::french_date;
use crate::identifiers::{
    ADDRESS_SCHEME, FRANCHISE_CODE, SIREN_SCHEME, SIRET_SCHEME, is_blank, normalize,
};
use crate::mentions::{self, Mention};
use crate::model::{Address, Customer, Discount, Exemption, Invoice, Kind, Line, Seller, Settings};

/// UNTDID 5189 allowance reason code: discount.
const DISCOUNT_CODE: &str = "95";

/// `whose` says which address it is in the error: `du vendeur`, `du client` or `de livraison`.
fn address(address: &Address, whose: &str) -> Result<PostalAddress, Error> {
    let mut postal = PostalAddress::new(
        address.street.as_str(),
        address.city.as_str(),
        address.post_code.as_str(),
        &address.country,
    )
    .map_err(|e| {
        Error::Input(format!(
            "[FX-ADDRESS] L'adresse {whose} « {} » est refusée : {e}. Vérifiez la rue, le code postal, la ville et le code pays (ISO 3166-1 alpha-2, ex. FR).",
            address.street
        ))
    })?;
    postal.line2.clone_from(&address.line2);
    Ok(postal)
}

/// `what` names the amount in the error, and is only formatted when there is one.
fn amount(value: Decimal, what: fmt::Arguments<'_>) -> Result<InvoiceAmount, Error> {
    InvoiceAmount::from_decimal_exact(value).map_err(|e| {
        Error::Input(format!(
            "[FX-AMOUNT] {what} « {value} » ne peut pas être représenté : {e}. Vérifiez le nombre de décimales et la taille de ce montant."
        ))
    })
}

fn seller_party(seller: &Seller) -> Result<Party, Error> {
    let mut party = Party::new(
        seller.name.as_str(),
        address(&seller.address, "du vendeur")?,
    );
    party.legal_registration = Some(Identifier::schemed(normalize(&seller.siren), SIREN_SCHEME));
    if let Some(siret) = &seller.siret {
        party
            .identifiers
            .push(Identifier::schemed(normalize(siret), SIRET_SCHEME));
    }
    party.vat_identifier = seller.vat_number.as_deref().map(normalize);
    if party.vat_identifier.is_none() {
        // BR-E-02 wants a VAT or tax registration identifier on an exempt invoice; a seller without
        // a VAT number, as under the franchise, gives its SIREN as its tax registration.
        party.tax_registration = Some(normalize(&seller.siren));
    }
    party
        .additional_legal_information
        .clone_from(&seller.legal_form);
    // BT-34 is mandatory in the French flow (BR-FR-13): the address registered in the e-invoicing
    // directory, which is the SIREN unless the seller registered another one.
    let address = seller
        .electronic_address
        .clone()
        .unwrap_or_else(|| normalize(&seller.siren));
    party.electronic_address = Some(Identifier::schemed(address, ADDRESS_SCHEME));
    party.contact.email.clone_from(&seller.email);
    party.contact.phone.clone_from(&seller.phone);
    Ok(party)
}

fn buyer_party(customer: &Customer) -> Result<Party, Error> {
    let mut party = Party::new(
        customer.name.as_str(),
        address(&customer.address, "du client")?,
    );
    if let Some(siren) = &customer.siren {
        party.legal_registration = Some(Identifier::schemed(normalize(siren), SIREN_SCHEME));
    }
    party.vat_identifier = customer.vat_number.as_deref().map(normalize);
    // BT-49: a French business is reached through the e-invoicing directory, at its SIREN unless
    // it registered another address. Anyone else is outside that flow and has no such address:
    // their e-mail stands in when given (scheme EM).
    party.electronic_address = if customer.is_french_business() {
        customer
            .electronic_address
            .clone()
            .or_else(|| customer.siren.as_deref().map(normalize))
            .map(|address| Identifier::schemed(address, ADDRESS_SCHEME))
    } else {
        customer.email.as_deref().map(Identifier::email)
    };
    party.contact.email.clone_from(&customer.email);
    Ok(party)
}

/// The VAT category a line's rate and the seller's regime call for, and the rate the line states.
fn vat_category<'a>(
    number: usize,
    line: &Line,
    settings: &Settings,
    invoice: &'a Invoice,
) -> Result<(&'a str, Option<Percentage>), Error> {
    if !(Decimal::ZERO..=Decimal::ONE_HUNDRED).contains(&line.vat_rate) {
        return Err(Error::Input(format!(
            "[FX-VAT-RANGE] Sur la ligne {number}, le taux de TVA « {} » (vat_rate) doit être compris entre 0 et 100 : un pourcentage, 20 pour 20 %, 5.5 pour 5,5 %.",
            line.vat_rate
        )));
    }
    if settings.vat_franchise {
        if !line.vat_rate.is_zero() {
            return Err(Error::Input(format!(
                "[FX-VAT-FRANCHISE-RATE] Sur la ligne {number}, le taux de TVA est {} % alors que FACTURX_VAT_FRANCHISE=true (art. 293 B du CGI) : une facture en franchise ne facture aucune TVA. Mettez vat_rate à 0, ou passez FACTURX_VAT_FRANCHISE à false si le vendeur collecte la TVA.",
                line.vat_rate
            )));
        }
        Ok(("E", Some(Percentage::ZERO)))
    } else if line.vat_rate.is_zero() {
        let Some(exemption) = &invoice.exemption else {
            return Err(Error::Input(format!(
                "[FX-VAT-NO-EXEMPTION] Sur la ligne {number}, un taux de TVA de 0 % demande une exonération (autoliquidation, livraison intracommunautaire, export…). Ajoutez .exemption(Exemption::reverse_charge()), Exemption::intra_community(), Exemption::export() ou Exemption::new(catégorie, mention) à la facture ; ou FACTURX_VAT_FRANCHISE=true si le vendeur est en franchise en base."
            )));
        };
        // BR-O-05: a line outside the scope of VAT states no rate.
        let rate = (exemption.category != "O").then_some(Percentage::ZERO);
        Ok((exemption.category.as_str(), rate))
    } else {
        Ok(("S", Some(Percentage::new(line.vat_rate))))
    }
}

fn check_exemption(exemption: &Exemption) -> Result<(), Error> {
    if Exemption::CATEGORIES.contains(&exemption.category.as_str()) {
        return Ok(());
    }
    Err(Error::Input(format!(
        "[FX-EXEMPTION-CATEGORY] La catégorie d'exonération « {} » (exemption.category) n'existe pas ; catégories acceptées : {}.",
        exemption.category,
        Exemption::CATEGORIES.join(", ")
    )))
}

/// Amounts already paid are positive; that they stay within the total is checked once it is known.
fn check_paid(invoice: &Invoice) -> Result<(), Error> {
    if let Some(paid) = invoice.paid.filter(|p| *p <= Decimal::ZERO) {
        return Err(Error::Input(format!(
            "[FX-PAID] Le montant déjà payé « {paid} » (paid) doit être supérieur à zéro. Retirez .paid(..) s'il n'y a rien à déduire."
        )));
    }
    match invoice.deposits.iter().find(|d| d.amount <= Decimal::ZERO) {
        Some(deposit) => Err(Error::Input(format!(
            "[FX-DEPOSIT-AMOUNT] L'acompte « {} » : le montant « {} » (deposits[].amount) doit être supérieur à zéro. Indiquez le montant TTC encaissé sur cet acompte.",
            deposit.number, deposit.amount
        ))),
        None => Ok(()),
    }
}

/// `line` is the number of the line a line discount sits on; a document discount has none.
fn discount_error(discount: &Discount, line: Option<usize>) -> Error {
    let reason = &discount.reason;
    let place = match line {
        Some(number) => format!("Sur la ligne {number}, la"),
        None => "La".to_owned(),
    };
    Error::Input(if discount.is_well_formed() {
        format!(
            "[FX-DISCOUNT-RANGE] {place} remise « {reason} » est négative ou dépasse le montant sur lequel elle s'applique (après les remises précédentes). Réduisez-la."
        )
    } else {
        format!(
            "[FX-DISCOUNT-SHAPE] {place} remise « {reason} » doit avoir un pourcentage ou un montant, pas les deux ni aucun. Utilisez Discount::percent(..) ou Discount::amount(..)."
        )
    })
}

/// What a discount carries in the XML, line or document alike: the amount taken off, and the base
/// and percentage when it is one.
struct DiscountFields {
    amount: InvoiceAmount,
    base_amount: Option<InvoiceAmount>,
    percentage: Option<Percentage>,
}

/// `place` names the discount in an error: `ligne 2, ` or nothing for the whole invoice.
fn discount_fields(
    discount: &Discount,
    base: Decimal,
    off: Decimal,
    place: &str,
) -> Result<DiscountFields, Error> {
    Ok(DiscountFields {
        amount: amount(off, format_args!("{place}remise"))?,
        base_amount: discount
            .percent
            .map(|_| amount(base, format_args!("{place}base de la remise")))
            .transpose()?,
        percentage: discount.percent.map(Percentage::new),
    })
}

/// A line discount, with its base when it is a percentage.
fn line_allowance(
    number: usize,
    discount: &Discount,
    gross: Decimal,
    off: Decimal,
) -> Result<LineAllowanceCharge, Error> {
    let fields = discount_fields(discount, gross, off, &format!("ligne {number}, "))?;
    Ok(LineAllowanceCharge {
        amount: fields.amount,
        base_amount: fields.base_amount,
        percentage: fields.percentage,
        reason: Some(discount.reason.clone()),
        reason_code: Some(Code::new(DISCOUNT_CODE)),
    })
}

fn invoice_line(
    number: usize,
    line: &Line,
    settings: &Settings,
    invoice: &Invoice,
) -> Result<InvoiceLine, Error> {
    let (category, rate) = vat_category(number, line, settings, invoice)?;
    let gross = line.gross_amount().ok_or_else(|| {
        Error::Input(format!(
            "[FX-LINE-OVERFLOW] Sur la ligne {number}, le montant est trop grand pour se calculer. Vérifiez quantity et unit_price."
        ))
    })?;
    let off = match &line.discount {
        None => Decimal::ZERO,
        Some(discount) => discount
            .on(gross)
            .ok_or_else(|| discount_error(discount, Some(number)))?,
    };
    let net = amount(gross - off, format_args!("ligne {number}, montant"))?;
    let mut built = InvoiceLine::new(
        number.to_string(),
        line.description.as_str(),
        Quantity::new(line.quantity),
        line.unit.as_str(),
        net,
        category,
        rate,
    )
    .with_price(PriceDetails {
        net_price: UnitPriceAmount::new(line.unit_price),
        ..PriceDetails::default()
    });
    if let Some(discount) = &line.discount {
        built
            .allowances
            .push(line_allowance(number, discount, gross, off)?);
    }
    Ok(built)
}

/// Document-level discounts, one per VAT group a percentage applies to. Each discount applies to
/// what the previous ones left of the group.
fn document_discounts(
    lines: &[InvoiceLine],
    invoice: &Invoice,
) -> Result<Vec<DocumentAllowanceCharge>, Error> {
    // The VAT groups and what is left of the net amount of their lines, in order of first
    // appearance.
    let mut groups: Vec<(LineVat, Decimal)> = Vec::new();
    for line in lines {
        let net = line.net_amount.into_decimal();
        match groups.iter_mut().find(|(vat, _)| *vat == line.vat) {
            Some((_, base)) => *base += net,
            None => groups.push((line.vat.clone(), net)),
        }
    }

    let mut allowances = Vec::new();
    for discount in &invoice.discounts {
        if discount.amount.is_some() && groups.len() > 1 {
            return Err(Error::Input(format!(
                "[FX-DISCOUNT-MULTI-RATE] La remise « {} » en montant porte sur plusieurs taux de TVA et ne peut pas se répartir. Exprimez-la en pourcentage (Discount::percent), ou appliquez-la à une ligne (Line::discount).",
                discount.reason
            )));
        }
        for (vat, left) in &mut groups {
            let off = discount
                .on(*left)
                .ok_or_else(|| discount_error(discount, None))?;
            let fields = discount_fields(discount, *left, off, "")?;
            allowances.push(DocumentAllowanceCharge {
                amount: fields.amount,
                base_amount: fields.base_amount,
                percentage: fields.percentage,
                vat: vat.clone(),
                reason: Some(discount.reason.clone()),
                reason_code: Some(Code::new(DISCOUNT_CODE)),
            });
            *left -= off;
        }
    }
    Ok(allowances)
}

/// Builds the EN 16931 invoice: lines, VAT breakdown and totals reconciled, mentions as notes.
pub(crate) fn build(
    seller: &Seller,
    settings: &Settings,
    invoice: &Invoice,
    mentions: &[Mention],
) -> Result<en16931::Invoice, Error> {
    if invoice.lines.is_empty() {
        return Err(Error::Input(
            "[FX-NO-LINES] La facture n'a aucune ligne (lines). Ajoutez au moins une ligne : .line(Line::new(description, quantité, prix unitaire HT, taux de TVA)).".to_owned(),
        ));
    }

    let mut builder = en16931::Invoice::builder(
        &profiles::EN16931,
        invoice.number.as_str(),
        invoice.issue_date,
        invoice.kind.code(),
        invoice.currency.as_str(),
    );
    if invoice.is_credit_note() {
        builder = builder.credit_note();
    }

    check_paid(invoice)?;

    let mut reconciler = Reconciler::new();
    if settings.vat_franchise {
        reconciler = reconciler.exemption("E", Some(mentions::FRANCHISE), Some(FRANCHISE_CODE));
    } else if let Some(exemption) = mentions::exemption(invoice) {
        check_exemption(exemption)?;
        reconciler = reconciler.exemption(
            exemption.category.as_str(),
            Some(exemption.reason.as_str()).filter(|reason| !is_blank(reason)),
            exemption.code.as_deref(),
        );
    }
    let total_paid = invoice.total_paid();
    if let Some(paid) = total_paid {
        reconciler = reconciler.paid(amount(paid, format_args!("montant déjà payé"))?);
    }

    let lines = invoice
        .lines
        .iter()
        .enumerate()
        .map(|(index, line)| invoice_line(index + 1, line, settings, invoice))
        .collect::<Result<Vec<_>, _>>()?;
    for discount in document_discounts(&lines, invoice)? {
        builder = builder.allowance(discount);
    }
    for line in lines {
        builder = builder.line(line);
    }

    for mention in mentions {
        let note = InvoiceNote::new(mention.text.as_str());
        builder = builder.note(match mention.subject {
            Some(subject) => note.with_subject(subject),
            None => note,
        });
    }
    for text in &invoice.notes {
        builder = builder.note(InvoiceNote::new(text.as_str()));
    }

    let mut out = builder
        .build_reconciled_with(&reconciler)
        .map_err(|e| {
            Error::Input(format!(
                "[FX-TOTALS] Les montants ne se calculent pas : {e}. Vérifiez quantity, unit_price, vat_rate, les remises et paid."
            ))
        })?;
    let gross = out.totals.gross_total.into_decimal();
    if let Some(paid) = total_paid.filter(|paid| *paid > gross) {
        return Err(Error::Input(format!(
            "[FX-PAID-EXCEEDS] Facture {} : les montants déjà payés ({paid}) dépassent le total TTC ({gross}). Vérifiez paid et deposits[].amount, qui sont des montants TTC.",
            invoice.number
        )));
    }
    out.business_process = Some(business_process(invoice, &out));
    complete(&mut out, seller, settings, invoice)?;
    Ok(out)
}

/// BT-23, the billing framework of the French flow: the nature of the operations (`B` goods, `S`
/// services, `M` mixed) and what the document is. `1` is the ordinary invoice, `4` the final
/// invoice that deducts deposits, `2` an invoice already paid in full when it is issued. Deposit
/// invoices and credit notes stay in the `1` series.
fn business_process(invoice: &Invoice, out: &en16931::Invoice) -> String {
    let ordinary = invoice.kind == Kind::Invoice;
    let paid_in_full = out.totals.paid == Some(out.totals.gross_total) && out.totals.due.is_zero();
    let series = if ordinary && !invoice.deposits.is_empty() {
        4
    } else if ordinary && paid_in_full {
        2
    } else {
        1
    };
    format!("{}{series}", invoice.nature.framework_letter())
}

/// The date of the sale or of the service (BT-72).
pub(crate) fn delivery_date(invoice: &Invoice) -> Date {
    invoice
        .delivery
        .as_ref()
        .and_then(|d| d.date)
        .or_else(|| invoice.corrects.as_ref().and_then(|c| c.date))
        .unwrap_or(invoice.issue_date)
}

/// Everything the totals do not depend on: parties, due date, payment, delivery, references.
fn complete(
    out: &mut en16931::Invoice,
    seller: &Seller,
    settings: &Settings,
    invoice: &Invoice,
) -> Result<(), Error> {
    out.seller = seller_party(seller)?;
    out.buyer = buyer_party(&invoice.customer)?;

    // A credit note is owed to the customer: no due date, no account to pay into. An invoice paid
    // in full has no account either, and its due date is the date it was paid (BR-FR-CO-09): the
    // one given with `.due(..)`, which may precede the invoice (BR-FR-CO-07), or else its own date.
    let paid_in_full = !invoice.is_credit_note() && out.totals.due.is_zero();
    if paid_in_full {
        let paid_on = invoice.due_date.unwrap_or(invoice.issue_date);
        out.due_date = Some(paid_on);
        out.payment_terms = Some(format!("Facture acquittée le {}", french_date(paid_on)));
    }
    if !invoice.is_credit_note() && !paid_in_full {
        let due = match invoice.due_date {
            Some(due) if due < invoice.issue_date => {
                return Err(Error::Input(format!(
                    "[FX-DUE-DATE-ORDER] La date d'échéance (due_date) {} précède la date de la facture (issue_date) {}. Corrigez l'une des deux, ou retirez .due(..) pour appliquer FACTURX_PAYMENT_DAYS ({} jours).",
                    french_date(due),
                    french_date(invoice.issue_date),
                    settings.payment_days
                )));
            }
            Some(due) => due,
            None => invoice
                .issue_date
                .checked_add_days(i32::from(settings.payment_days))
                .ok_or_else(|| {
                    Error::Input(format!(
                        "[FX-DUE-DATE-RANGE] La date d'échéance sort des dates représentables : issue_date plus FACTURX_PAYMENT_DAYS ({}). Vérifiez ces deux valeurs.",
                        settings.payment_days
                    ))
                })?,
        };
        out.due_date = Some(due);
        out.payment_terms = Some(format!("Paiement au plus tard le {}", french_date(due)));

        if let Some(iban) = &seller.iban {
            if !is_valid_iban(iban) {
                return Err(Error::Input(format!(
                    "[FX-IBAN] FACTURX_IBAN « {iban} » n'est pas un IBAN valide (clé de contrôle fausse). Corrigez-le dans .env, ou le champ iban du Seller si le service est construit dans le code."
                )));
            }
            let mut payment =
                PaymentInstructions::sepa_credit_transfer(normalize(iban), seller.bic.as_deref());
            payment.remittance_information = Some(invoice.number.clone());
            out.payment = Some(payment);
        }
    }

    // BT-72, the date of the sale or of the service, is a mandatory mention in France. Without one,
    // a credit note takes the date of the invoice it corrects and any other document its own date.
    let delivery = invoice.delivery.as_ref();
    out.delivery = Some(Delivery {
        address: delivery
            .and_then(|d| d.address.as_ref())
            .map(|a| address(a, "de livraison"))
            .transpose()?,
        date: Some(delivery_date(invoice)),
        ..Delivery::default()
    });

    // BG-3: the invoice a credit note corrects, and the deposit invoices a final invoice deducts.
    let corrected = invoice.corrects.iter().map(|c| (c.number.as_str(), c.date));
    let deposits = invoice.deposits.iter().map(|d| (d.number.as_str(), d.date));
    out.preceding_invoices = corrected
        .chain(deposits)
        .map(|(number, date)| PrecedingInvoice {
            reference: DocumentReference::new(number),
            issue_date: date,
        })
        .collect();

    out.purchase_order_reference = invoice
        .purchase_order
        .as_deref()
        .map(DocumentReference::new);
    out.buyer_reference.clone_from(&invoice.buyer_reference);
    Ok(())
}
