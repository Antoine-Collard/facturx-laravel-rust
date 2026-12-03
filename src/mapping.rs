//! From [`crate::Invoice`] to the EN 16931 model.

use std::fmt;

use en16931::invoice::{
    Code, Delivery, DocumentAllowanceCharge, LineAllowanceCharge, LineVat, Party, PaymentCard,
    PaymentInstructions, PaymentMeans, PostalAddress, PrecedingInvoice, PriceDetails,
};
use en16931::reconcile::Reconciler;
use en16931::validation::rules::xrechnung::is_valid_iban;
use en16931::{
    Date, DocumentReference, Identifier, InvoiceAmount, InvoiceLine, InvoiceNote, Percentage,
    Quantity, UnitPriceAmount, profiles,
};
use rust_decimal::Decimal;

use crate::error::Error;
use crate::format::{french_date, french_number};
use crate::identifiers::{
    ADDRESS_SCHEME, FRANCHISE_CODE, SIREN_SCHEME, SIRET_SCHEME, is_blank,
    is_valid_sepa_creditor_id, is_valid_siren, normalize,
};
use crate::mentions::{self, Mention};
use crate::model::{
    Address, Customer, Discount, Exemption, Invoice, Kind, Line, Nature, Payment, Seller, Settings,
};

/// UNTDID 5189 allowance reason code: discount.
const DISCOUNT_CODE: &str = "95";

/// `whose` says which address it is in the error: `du vendeur`, `du client` or `de livraison`.
fn address(address: &Address, whose: &str) -> Result<PostalAddress, Error> {
    // A French address has a street, a post code and a city. Some countries have no post codes, so
    // abroad the city is enough, and a blank field is left out rather than written empty.
    let french = crate::french::FRENCH_COUNTRIES.contains(&address.country.as_str());
    let required: &[&String] = if french {
        &[&address.street, &address.post_code, &address.city]
    } else {
        &[&address.city]
    };
    if required.iter().any(|field| is_blank(field)) {
        return Err(Error::Input(format!(
            "[FX-ADDRESS] L'adresse {whose} est incomplète : la rue (street), le code postal (post_code) et la ville (city) sont obligatoires en France, la ville (city) à l'étranger."
        )));
    }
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
    if is_blank(&address.street) {
        postal.line1 = None;
    }
    if is_blank(&address.post_code) {
        postal.post_code = None;
    }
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
    // BT-33: the legal form and share capital, then the trade or crafts register entry.
    let legal: Vec<&str> = [&seller.legal_form, &seller.registration]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect();
    party.additional_legal_information = (!legal.is_empty()).then(|| legal.join(" · "));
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
    // BT-49: a business in the e-invoicing flow is reached through the directory, at its SIREN
    // unless it registered another address. Anyone else is outside that flow and has no such
    // address: their e-mail stands in when given (scheme EM).
    party.electronic_address = if customer.is_in_e_invoicing_flow() {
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

fn check_exemption(exemption: &Exemption, nature: Nature) -> Result<(), Error> {
    if !Exemption::CATEGORIES.contains(&exemption.category.as_str()) {
        return Err(Error::Input(format!(
            "[FX-EXEMPTION-CATEGORY] La catégorie d'exonération « {} » (exemption.category) n'existe pas ; catégories acceptées : {}.",
            exemption.category,
            Exemption::CATEGORIES.join(", ")
        )));
    }
    // The invoice must say why no VAT is charged: the provision that exempts it, or the reverse
    // charge (CGI, ann. II, art. 242 nonies A, 12° and 13°).
    if is_blank(&exemption.reason) {
        return Err(Error::Input(format!(
            "[FX-EXEMPTION-REASON] L'exonération de catégorie {} n'a pas de mention (exemption.reason) : écrivez la disposition qui exonère, ou « Autoliquidation ».",
            exemption.category
        )));
    }
    // An intra-community supply and an export are deliveries of goods.
    if ["K", "G"].contains(&exemption.category.as_str()) && nature == Nature::Services {
        return Err(Error::Input(format!(
            "[FX-EXEMPTION-NATURE] L'exonération de catégorie {} (livraison intracommunautaire ou exportation) porte sur des biens, alors que la facture est de prestations de services. Pour un service à une entreprise d'un autre pays de l'UE, utilisez Exemption::eu_reverse_charge() ; sinon corrigez .nature(..).",
            exemption.category
        )));
    }
    // The Factur-X code list accepts the French and European VATEX codes, not the national codes of
    // other countries that EN 16931 lists. The franchise code is the package's own, under
    // FACTURX_VAT_FRANCHISE.
    match &exemption.code {
        Some(code) if !code.starts_with("VATEX-FR-") && !code.starts_with("VATEX-EU-") => {
            Err(Error::Input(format!(
                "[FX-EXEMPTION-CODE] Le code d'exonération « {code} » (exemption.code) n'est pas un code VATEX français ou européen (VATEX-FR-…, VATEX-EU-…) : Factur-X le refuse. Choisissez le code VATEX qui correspond à l'exonération, ou retirez-le."
            )))
        }
        Some(code) if code == FRANCHISE_CODE => Err(Error::Input(format!(
            "[FX-EXEMPTION-CODE] Le code {code} est celui de la franchise en base : réglez FACTURX_VAT_FRANCHISE=true au lieu de le donner dans une exonération."
        ))),
        _ => Ok(()),
    }
}

/// What only some documents carry: a credit note owes the customer, so nothing was paid on it and
/// it falls due on no date; only a credit note corrects an earlier invoice (a corrective invoice,
/// type 384, is not issued).
fn check_kind(invoice: &Invoice) -> Result<(), Error> {
    let refusal = if invoice.is_credit_note() && invoice.paid.is_some() {
        Some("un avoir ne porte pas de montant déjà payé (paid) : son montant est dû au client")
    } else if invoice.is_credit_note() && invoice.due_date.is_some() {
        Some("un avoir n'a pas d'échéance (due_date)")
    } else if invoice.is_credit_note() && invoice.payment.is_some() {
        Some("un avoir ne se règle pas par le client : retirez .payment(..)")
    } else if !invoice.is_credit_note() && invoice.corrects.is_some() {
        Some(
            "seul un avoir cite la facture qu'il corrige (corrects) : pour corriger une facture, émettez un avoir avec Invoice::credit_note, puis une nouvelle facture",
        )
    } else {
        None
    };
    match refusal {
        Some(refusal) => Err(Error::Input(format!(
            "[FX-KIND] Document {} ({}) : {refusal}.",
            invoice.number,
            invoice.kind.title()
        ))),
        None => Ok(()),
    }
}

/// Coded notes have a code, one note per code, and none of the codes the package writes itself.
fn check_coded_notes(invoice: &Invoice) -> Result<(), Error> {
    let refusal = |subject: &str, why: &str| {
        Err(Error::Input(format!(
            "[FX-NOTE-SUBJECT] Note codée « {subject} » : {why}."
        )))
    };
    for (index, note) in invoice.coded_notes.iter().enumerate() {
        let subject = note.subject.as_str();
        if subject.is_empty() {
            return refusal(subject, "donnez son code UNTDID 4451 (PAI, ABU, TXD…)");
        }
        if ["AAB", "PMD", "PMT", "BAR"].contains(&subject) {
            return refusal(
                subject,
                "ce code est écrit par le paquet lui-même (escompte AAB, pénalités PMD, indemnité PMT, traitement BAR) ; réglez l'escompte avec .early_payment_discount(..) et les pénalités avec FACTURX_LATE_PENALTIES",
            );
        }
        if invoice.coded_notes[..index]
            .iter()
            .any(|earlier| earlier.subject == subject)
        {
            return refusal(
                subject,
                "un code ne figure qu'une fois (BR-FR-06) ; réunissez les textes en une note",
            );
        }
    }
    Ok(())
}

/// A character XML 1.0 cannot carry, which the XML would drop while the PDF prints it.
fn is_forbidden_in_xml(c: char) -> bool {
    (c < '\u{20}' && !matches!(c, '\t' | '\n' | '\r')) || matches!(c, '\u{FFFE}' | '\u{FFFF}')
}

/// The texts printed and carried in the XML say the same thing in both.
fn check_text(invoice: &Invoice) -> Result<(), Error> {
    let customer = &invoice.customer;
    let texts = [
        customer.name.as_str(),
        &customer.address.street,
        &customer.address.city,
    ]
    .into_iter()
    .chain(invoice.lines.iter().map(|l| l.description.as_str()))
    .chain(invoice.notes.iter().map(String::as_str))
    .chain(invoice.coded_notes.iter().map(|n| n.text.as_str()))
    .chain(invoice.exemption.iter().map(|e| e.reason.as_str()));
    for text in texts {
        if text.chars().any(is_forbidden_in_xml) {
            return Err(Error::Input(format!(
                "[FX-TEXT] Le texte « {} » contient un caractère de contrôle que le XML ne peut pas porter : retirez-le.",
                text.escape_debug()
            )));
        }
    }
    Ok(())
}

/// What a document must say before it can be mapped: its nature, an exemption that applies, text
/// where text is printed, deposits on a final invoice only.
fn check_input(settings: &Settings, invoice: &Invoice) -> Result<(), Error> {
    if invoice.nature.is_none() {
        return Err(Error::Input(format!(
            "[FX-NATURE] Le document {} ne dit pas la nature des opérations (nature), mention obligatoire qui fixe aussi le cadre de facturation (BT-23). Ajoutez .nature(Nature::Goods) pour des livraisons de biens, Nature::Services pour des prestations de services, Nature::Mixed pour des biens et des services indépendants ; un bien accessoire à une prestation suit la prestation.",
            invoice.number
        )));
    }
    if !invoice.deposits.is_empty() && invoice.kind != Kind::Invoice {
        return Err(Error::Input(format!(
            "[FX-DEPOSIT-KIND] Le document {} ({}) reprend des acomptes : seule une facture définitive (Invoice::new) les reprend. Retirez deposits de ce document.",
            invoice.number,
            invoice.kind.title()
        )));
    }
    check_kind(invoice)?;
    if let Some(exemption) = &invoice.exemption {
        let used = invoice
            .lines
            .iter()
            .chain(&deposit_lines(invoice))
            .any(|l| l.vat_rate.is_zero());
        if settings.vat_franchise || !used {
            return Err(Error::Input(format!(
                "[FX-EXEMPTION-UNUSED] L'exonération « {} » ne s'applique à aucune ligne : elle ne vaut que pour les lignes à 0 %, et pas en franchise en base. Mettez vat_rate à 0 sur les lignes exonérées, ou retirez .exemption(..).",
                exemption.reason
            )));
        }
    }
    check_coded_notes(invoice)?;
    check_text(invoice)?;
    if invoice
        .exemption
        .as_ref()
        .is_some_and(|e| e.category == "K")
        && invoice
            .delivery
            .as_ref()
            .and_then(|d| d.address.as_ref())
            .is_none()
    {
        return Err(Error::Input(
            "[FX-EXEMPTION-DELIVERY] Une livraison intracommunautaire indique où les biens sont livrés, dans un autre pays de l'UE (BR-IC-12) : ajoutez .delivered_to(adresse) et .delivered_on(date).".to_owned(),
        ));
    }
    if is_blank(&invoice.customer.name) {
        return Err(Error::Input(
            "[FX-BLANK] Le nom du client (customer.name) est vide.".to_owned(),
        ));
    }
    // BT-49 is mandatory (BR-FR-12). A business in the e-invoicing flow has its directory address;
    // anyone else is reached at their e-mail, the only address the invoice can name for them.
    if !invoice.customer.is_in_e_invoicing_flow() && invoice.customer.email.is_none() {
        return Err(Error::Input(format!(
            "[FX-CUSTOMER-EMAIL] Le client « {} » n'est pas dans l'annuaire de la facturation électronique (particulier, entreprise à l'étranger, en Guyane ou à Mayotte) : donnez son adresse e-mail avec .email(..). La facture la porte comme adresse électronique du client (BT-49), obligatoire (BR-FR-12).",
            invoice.customer.name
        )));
    }
    if let Some(number) = invoice.lines.iter().position(|l| is_blank(&l.description)) {
        return Err(Error::Input(format!(
            "[FX-BLANK] La ligne {} n'a pas de description (description) : dites ce qui est vendu.",
            number + 1
        )));
    }
    Ok(())
}

/// Amounts already paid and deposits taken back are positive; that they stay within the total is
/// checked once it is known.
fn check_paid(invoice: &Invoice) -> Result<(), Error> {
    if let Some(paid) = invoice.paid.filter(|p| *p <= Decimal::ZERO) {
        return Err(Error::Input(format!(
            "[FX-PAID] Le montant déjà payé « {paid} » (paid) doit être supérieur à zéro. Retirez .paid(..) s'il n'y a rien à déduire."
        )));
    }
    match invoice
        .deposits
        .iter()
        .find(|d| d.net_amount <= Decimal::ZERO)
    {
        Some(deposit) => Err(Error::Input(format!(
            "[FX-DEPOSIT-AMOUNT] L'acompte « {} » : le montant « {} » (deposits[].net_amount) doit être supérieur à zéro. Indiquez le montant HT de cette facture d'acompte au taux de TVA donné.",
            deposit.number, deposit.net_amount
        ))),
        None => Ok(()),
    }
}

/// The deposit invoices taken back, as lines of quantity −1 at their rate (XP Z12-014, annex A,
/// cases 20 and 21): the VAT of the final invoice is then the VAT still owed, which is what the
/// administration pre-fills the seller's VAT return with.
pub(crate) fn deposit_lines(invoice: &Invoice) -> Vec<Line> {
    invoice
        .deposits
        .iter()
        .map(|deposit| {
            Line::new(
                format!(
                    "Reprise de l'acompte {} du {}",
                    deposit.number,
                    french_date(deposit.date)
                ),
                Decimal::NEGATIVE_ONE,
                deposit.net_amount,
                deposit.vat_rate,
            )
        })
        .collect()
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
            // Nothing taken off this rate, such as a percentage of a base already used up.
            if off.is_zero() {
                continue;
            }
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

/// The deposits taken back, numbered after the lines sold. Each states its amount as gross and net
/// price (BT-148, BT-146), as XP Z12-014 describes it.
fn taken_back(settings: &Settings, invoice: &Invoice) -> Result<Vec<InvoiceLine>, Error> {
    deposit_lines(invoice)
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let mut built = invoice_line(invoice.lines.len() + index + 1, line, settings, invoice)?;
            built.price.gross_price = Some(UnitPriceAmount::new(line.unit_price));
            Ok(built)
        })
        .collect()
}

/// The mentions, then the free notes, then the coded notes (BT-21, BT-22).
fn notes(mentions: &[Mention], invoice: &Invoice) -> Vec<InvoiceNote> {
    let mentions = mentions.iter().map(|mention| {
        let note = InvoiceNote::new(mention.text.as_str());
        match mention.subject {
            Some(subject) => note.with_subject(subject),
            None => note,
        }
    });
    let free = invoice
        .notes
        .iter()
        .map(|text| InvoiceNote::new(text.as_str()));
    let coded = invoice
        .coded_notes
        .iter()
        .map(|note| InvoiceNote::new(note.text.as_str()).with_subject(note.subject.as_str()));
    mentions.chain(free).chain(coded).collect()
}

/// The due date of a document still to be paid: the one given, which cannot precede the invoice,
/// or `FACTURX_PAYMENT_DAYS` after it; for a French business, within the legal term.
fn due_date(settings: &Settings, invoice: &Invoice) -> Result<Date, Error> {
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
    if invoice.customer.is_french_business()
        && !invoice.derogatory_payment_term
        && let Some(limit) = latest_due_date(invoice.issue_date)
        && due > limit
    {
        return Err(Error::Input(format!(
            "[FX-DUE-DATE-LIMIT] Facture {} : l'échéance du {} dépasse le délai de paiement légal entre entreprises, 60 jours après la facture ou 45 jours fin de mois (Code de commerce, art. L441-10), soit le {} au plus tard. Raccourcissez .due(..) ou FACTURX_PAYMENT_DAYS ; si un délai dérogatoire s'applique à votre secteur (art. L441-11) et figure au contrat, ajoutez .derogatory_payment_term().",
            invoice.number,
            french_date(due),
            french_date(limit)
        )));
    }
    Ok(due)
}

/// The document type code (BT-3): its kind's, or under self-billing the self-billed twin the
/// French flow defines (389 for 380, 261 for 381, 500 for 386).
fn document_code(invoice: &Invoice) -> Result<&'static str, Error> {
    let refusal = |why: &str| {
        Err(Error::Input(format!(
            "[FX-SELF-BILLED] Facture {} : {why}",
            invoice.number
        )))
    };
    if invoice.issued_by.as_deref().is_some_and(is_blank) {
        return refusal("donnez le nom du tiers qui l'établit, .issued_by(nom).");
    }
    if !invoice.self_billed {
        return Ok(invoice.kind.code());
    }
    if invoice.issued_by.is_some() {
        return refusal(
            "une autofacture est établie par le client lui-même : retirez .issued_by(..), ou .self_billed() si un tiers l'établit.",
        );
    }
    if !invoice.customer.is_in_e_invoicing_flow() {
        return refusal(
            "l'autofacturation se fait entre entreprises établies en France : le client, qui l'établit, a un SIREN (Customer::business).",
        );
    }
    match invoice.kind {
        Kind::Invoice => Ok("389"),
        Kind::CreditNote => Ok("261"),
        Kind::Deposit => Ok("500"),
        Kind::DepositCreditNote => refusal(
            "un avoir sur acompte n'a pas de type autofacturé dans le flux français (503 n'a pas d'équivalent) : émettez un avoir autofacturé ordinaire, Invoice::credit_note.",
        ),
    }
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
    check_input(settings, invoice)?;

    let mut builder = en16931::Invoice::builder(
        &profiles::EN16931,
        invoice.number.as_str(),
        invoice.issue_date,
        document_code(invoice)?,
        invoice.currency.as_str(),
    );
    if invoice.is_credit_note() {
        builder = builder.credit_note();
    }

    check_paid(invoice)?;

    let mut reconciler = Reconciler::new();
    if settings.vat_franchise {
        reconciler = reconciler.exemption(
            "E",
            Some(mentions::franchise(settings, invoice.issue_date)),
            Some(FRANCHISE_CODE),
        );
    } else if let Some(exemption) = mentions::exemption(invoice) {
        check_exemption(exemption, invoice.operations())?;
        reconciler = reconciler.exemption(
            exemption.category.as_str(),
            Some(exemption.reason_on(invoice.issue_date)).filter(|reason| !is_blank(reason)),
            exemption.code.as_deref(),
        );
    }
    if let Some(paid) = invoice.paid {
        reconciler = reconciler.paid(amount(paid, format_args!("montant déjà payé"))?);
    }

    let lines = invoice
        .lines
        .iter()
        .enumerate()
        .map(|(index, line)| invoice_line(index + 1, line, settings, invoice))
        .collect::<Result<Vec<_>, _>>()?;
    // Discounts apply to what is sold, not to the deposits taken back.
    for discount in document_discounts(&lines, invoice)? {
        builder = builder.allowance(discount);
    }
    for line in lines.into_iter().chain(taken_back(settings, invoice)?) {
        builder = builder.line(line);
    }
    for note in notes(mentions, invoice) {
        builder = builder.note(note);
    }

    let mut out = builder
        .build_reconciled_with(&reconciler)
        .map_err(|e| {
            Error::Input(format!(
                "[FX-TOTALS] Les montants ne se calculent pas : {e}. Vérifiez quantity, unit_price, vat_rate, les remises et paid."
            ))
        })?;
    if let Some(row) = out
        .vat_breakdown
        .iter()
        .find(|row| row.taxable_amount.into_decimal().is_sign_negative())
    {
        return Err(Error::Input(format!(
            "[FX-DEPOSIT-EXCEEDS] Facture {} : au taux de TVA de {} %, la base HT est négative ({}) : les acomptes repris ou les lignes négatives dépassent ce qui est facturé à ce taux. Vérifiez deposits[].net_amount et deposits[].vat_rate, le montant HT de chaque facture d'acompte taux par taux, et les quantités négatives.",
            invoice.number,
            french_number(row.rate.map_or(Decimal::ZERO, Percentage::into_decimal), 0),
            row.taxable_amount
        )));
    }
    let gross = out.totals.gross_total.into_decimal();
    if let Some(paid) = invoice.paid.filter(|paid| *paid > gross) {
        return Err(Error::Input(format!(
            "[FX-PAID-EXCEEDS] Facture {} : le montant déjà payé ({paid}) dépasse le total TTC ({gross}). Vérifiez paid, qui est un montant TTC.",
            invoice.number
        )));
    }
    out.business_process = Some(business_process(invoice, &out));
    // BT-8: without it, VAT on services is due when they are paid, and the seller owes the
    // platforms a « Encaissée » status (XP Z12-014, annex A, case 2). A seller who opted for VAT
    // on debits says so with code 3 (5 in CII): VAT due when the invoice is issued.
    if mentions::vat_on_debits(settings, invoice) {
        out.vat_point_date_code = Some(Code::new("3"));
    }
    complete(&mut out, seller, settings, invoice)?;
    vat_in_euros(&mut out, invoice)?;
    Ok(out)
}

/// BT-6 and BT-111: an invoice in another currency also gives its VAT total in euros
/// (BR-FR-CO-12), converted at the rate the European Central Bank last published on the day the
/// VAT is due (CGI, art. 266, 1 bis).
fn vat_in_euros(out: &mut en16931::Invoice, invoice: &Invoice) -> Result<(), Error> {
    let foreign = !invoice.currency.trim().eq_ignore_ascii_case("EUR");
    let refusal = |why: &str| {
        Err(Error::Input(format!(
            "[FX-EXCHANGE-RATE] Facture {} en {} : {why}",
            invoice.number, invoice.currency
        )))
    };
    match invoice.exchange_rate {
        None if foreign => refusal(
            "donnez .exchange_rate(taux), les unités de cette devise pour un euro, dernier taux publié par la Banque centrale européenne le jour où la TVA est exigible ; la facture donne alors sa TVA en euros.",
        ),
        Some(_) if !foreign => {
            refusal("une facture en euros n'a pas de taux de change : retirez .exchange_rate(..).")
        }
        Some(rate) if rate <= Decimal::ZERO => refusal("le taux de change doit être positif."),
        Some(rate) => {
            let vat = out
                .totals
                .vat_total
                .map_or(Decimal::ZERO, InvoiceAmount::into_decimal);
            let euros = (vat / rate)
                .round_dp_with_strategy(2, rust_decimal::RoundingStrategy::MidpointAwayFromZero);
            out.vat_accounting_currency = Some(Code::new("EUR"));
            out.totals.vat_total_accounting =
                Some(amount(euros, format_args!("total de TVA en euros"))?);
            Ok(())
        }
        None => Ok(()),
    }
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
    format!("{}{series}", invoice.operations().framework_letter())
}

/// Nothing is left to pay because a payment covered what remained. A document whose total is zero,
/// or that its deposits cover, was not paid on any date; a credit note is owed to the customer.
pub(crate) fn is_paid_in_full(invoice: &Invoice, out: &en16931::Invoice) -> bool {
    !invoice.is_credit_note() && out.totals.due.is_zero() && invoice.paid.is_some()
}

/// The date of the sale or of the service (BT-72): the one given, else on a credit note the date of
/// the invoice it corrects, else the document's own date. A deposit invoice states instead the date
/// the deposit was paid (CGI, ann. II, art. 242 nonies A, 10°): the one given, or the payment date
/// of a deposit invoice paid in full, and none while it is unpaid.
pub(crate) fn delivery_date(invoice: &Invoice) -> Option<Date> {
    let given = invoice.delivery.as_ref().and_then(|d| d.date);
    if invoice.kind == Kind::Deposit {
        return given.or_else(|| invoice.paid.and(invoice.due_date));
    }
    Some(
        given
            .or_else(|| invoice.corrects.as_ref().and_then(|c| c.date))
            .unwrap_or(invoice.issue_date),
    )
}

/// The last day of the month of `date`.
fn end_of_month(date: Date) -> Option<Date> {
    let (year, month) = match date.month() {
        12 => (date.year().checked_add(1)?, 1),
        month => (date.year(), month + 1),
    };
    Date::new(year, month, 1).ok()?.checked_add_days(-1)
}

/// The latest due date the law allows between businesses (Code de commerce, art. L441-10, I): 60
/// days after the invoice, or 45 days end of month when agreed, which is reckoned two ways: 45
/// days then the end of that month, or the end of the invoice's month then 45 days. The latest of
/// the three. `None` when the date cannot be computed.
fn latest_due_date(issue_date: Date) -> Option<Date> {
    let later = |a: Date, b: Date| if a > b { a } else { b };
    let sixty_days = issue_date.checked_add_days(60)?;
    let then_end_of_month = end_of_month(issue_date.checked_add_days(45)?)?;
    let end_of_month_then = end_of_month(issue_date)?.checked_add_days(45)?;
    Some(later(
        sixty_days,
        later(then_end_of_month, end_of_month_then),
    ))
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
    // in full has no account either. It was paid on the date given with `.due(..)`, which must be
    // given, as the invoice states it, and cannot follow the invoice (XP Z12-014, annex A, case
    // 2). That date is its due date in the B2/S2/M2 framework (BR-FR-CO-09) and on a deposit
    // invoice; any other document may not fall due before its date (BR-FR-CO-07), so it falls due
    // on its date.
    let paid_in_full = is_paid_in_full(invoice, out);
    if paid_in_full {
        let Some(paid_on) = invoice
            .due_date
            .filter(|paid_on| *paid_on <= invoice.issue_date)
        else {
            return Err(Error::Input(format!(
                "[FX-PAID-DATE] La facture {} est acquittée : donnez la date à laquelle elle a été payée avec .due(date) (due_date), au plus tard sa date du {}.",
                invoice.number,
                french_date(invoice.issue_date)
            )));
        };
        let paid_framework = out
            .business_process
            .as_deref()
            .is_some_and(|code| code.ends_with('2'));
        out.due_date = Some(if paid_framework || invoice.kind == Kind::Deposit {
            paid_on
        } else {
            invoice.issue_date
        });
        out.payment_terms = Some(format!("Facture acquittée le {}", french_date(paid_on)));
        // Paid by card: the invoice says how. A transfer leaves nothing to state, and a direct debit
        // has nothing left to debit.
        match &invoice.payment {
            Some(Payment::Card { .. }) => {
                out.payment = Some(payment_instructions(seller, invoice)?);
            }
            Some(Payment::Intermediary { name, siren }) => {
                paid_through(out, seller, invoice, paid_on, name, siren.as_deref())?;
            }
            Some(Payment::DirectDebit { .. }) => return Err(nothing_to_debit(invoice)),
            _ => {}
        }
    }
    // Nothing to pay without a payment: a total of zero, or deposits that cover everything. It
    // falls due on its date, and has no account to pay into.
    let nothing_due = !invoice.is_credit_note() && !paid_in_full && out.totals.due.is_zero();
    if nothing_due {
        out.due_date = Some(invoice.issue_date);
        out.payment_terms = Some("Aucun montant à régler".to_owned());
        if matches!(invoice.payment, Some(Payment::DirectDebit { .. })) {
            return Err(nothing_to_debit(invoice));
        }
    }
    if matches!(invoice.payment, Some(Payment::Intermediary { .. })) && !paid_in_full {
        return Err(not_paid_through(invoice));
    }
    if !invoice.is_credit_note() && !paid_in_full && !nothing_due {
        let due = due_date(settings, invoice)?;
        out.due_date = Some(due);
        out.payment_terms = Some(match &invoice.payment {
            // The invoice tells the customer when the account is debited: the pre-notification a
            // SEPA direct debit owes.
            Some(Payment::DirectDebit { .. }) => {
                format!("Prélèvement SEPA le {}", french_date(due))
            }
            _ => format!("Paiement au plus tard le {}", french_date(due)),
        });
        // Without an account, a transfer is not described: the customer is told how to pay
        // elsewhere.
        if seller.iban.is_some() || invoice.payment.is_some() {
            out.payment = Some(payment_instructions(seller, invoice)?);
        }
    }

    contract_and_period(out, invoice)?;

    // BT-72, the date of the sale or of the service, is a mandatory mention in France; see
    // `delivery_date` for the documents that state another date or none.
    let delivered_to = invoice
        .delivery
        .as_ref()
        .and_then(|d| d.address.as_ref())
        .map(|a| address(a, "de livraison"))
        .transpose()?;
    // CII always writes the delivery block, and an empty one draws a warning (PEPPOL-EN16931-R008):
    // an unpaid deposit invoice, which prints no date, carries its own date there.
    out.delivery = Some(Delivery {
        address: delivered_to,
        date: Some(delivery_date(invoice).unwrap_or(invoice.issue_date)),
        ..Delivery::default()
    });

    // BG-3: the invoice a credit note corrects, and the deposit invoices a final invoice deducts.
    // A deposit invoice taken back at several rates is named once.
    let corrected = invoice.corrects.iter().map(|c| (c.number.as_str(), c.date));
    let deposits = invoice
        .deposits
        .iter()
        .map(|d| (d.number.as_str(), Some(d.date)));
    let mut preceding: Vec<(&str, Option<Date>)> = Vec::new();
    for reference in corrected.chain(deposits) {
        if !preceding.contains(&reference) {
            preceding.push(reference);
        }
    }
    out.preceding_invoices = preceding
        .into_iter()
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

/// BT-12, the contract, and BG-14, the period the invoice covers.
fn contract_and_period(out: &mut en16931::Invoice, invoice: &Invoice) -> Result<(), Error> {
    out.contract_reference = invoice.contract.as_deref().map(DocumentReference::new);
    if let Some(period) = invoice.period {
        if period.end < period.start {
            return Err(Error::Input(format!(
                "[FX-PERIOD] Facture {} : la période se termine le {}, avant son début le {}. Corrigez .period(début, fin).",
                invoice.number,
                french_date(period.end),
                french_date(period.start)
            )));
        }
        out.invoicing_period = Some(en16931::invoice::Period {
            start: Some(period.start),
            end: Some(period.end),
        });
    }
    Ok(())
}

fn nothing_to_debit(invoice: &Invoice) -> Error {
    Error::Input(format!(
        "[FX-PAYMENT] Facture {} : il ne reste rien à payer, donc rien à prélever. Retirez .payment(Payment::direct_debit(..)), ou le montant déjà payé (paid).",
        invoice.number
    ))
}

/// BG-16: the transfer to the seller's account, the direct debit of the customer's, or the card.
fn payment_instructions(seller: &Seller, invoice: &Invoice) -> Result<PaymentInstructions, Error> {
    match invoice.payment.as_ref().unwrap_or(&Payment::Transfer) {
        Payment::Transfer => {
            let Some(iban) = &seller.iban else {
                return Err(Error::Input(format!(
                    "[FX-PAYMENT] Facture {} : un paiement par virement demande le compte du vendeur. Renseignez FACTURX_IBAN dans .env.",
                    invoice.number
                )));
            };
            if !is_valid_iban(&normalize(iban)) {
                return Err(Error::Input(format!(
                    "[FX-IBAN] FACTURX_IBAN « {iban} » n'est pas un IBAN valide (clé de contrôle fausse). Corrigez-le dans .env, ou le champ iban du Seller si le service est construit dans le code."
                )));
            }
            let mut payment =
                PaymentInstructions::sepa_credit_transfer(normalize(iban), seller.bic.as_deref());
            payment.remittance_information = Some(invoice.number.clone());
            Ok(payment)
        }
        Payment::DirectDebit {
            mandate,
            debtor_iban,
        } => {
            let Some(creditor) = seller
                .sepa_creditor_id
                .as_deref()
                .filter(|id| is_valid_sepa_creditor_id(id))
            else {
                return Err(Error::Input(format!(
                    "[FX-CREDITOR-ID] Facture {} : un prélèvement SEPA demande l'identifiant créancier SEPA (ICS) du vendeur. Renseignez FACTURX_SEPA_CREDITOR_ID dans .env (FR72ZZZ123456), tel que votre banque l'a attribué.",
                    invoice.number
                )));
            };
            if is_blank(mandate) {
                return Err(Error::Input(format!(
                    "[FX-MANDATE] Facture {} : donnez la référence du mandat de prélèvement signé par le client (Payment::direct_debit(mandat, iban)).",
                    invoice.number
                )));
            }
            if !is_valid_iban(&normalize(debtor_iban)) {
                return Err(Error::Input(format!(
                    "[FX-DEBTOR-IBAN] Facture {} : « {debtor_iban} » n'est pas un IBAN valide pour le compte à prélever. Donnez l'IBAN du mandat signé par le client.",
                    invoice.number
                )));
            }
            Ok(PaymentInstructions::sepa_direct_debit(
                mandate.trim(),
                normalize(creditor),
                normalize(debtor_iban),
            ))
        }
        Payment::Card { last_digits } => {
            if let Some(digits) = last_digits
                && !(digits.len() == 4 && digits.chars().all(|c| c.is_ascii_digit()))
            {
                return Err(Error::Input(format!(
                    "[FX-CARD] Facture {} : « {digits} » n'est pas la fin d'un numéro de carte. Donnez ses 4 derniers chiffres, jamais le numéro complet.",
                    invoice.number
                )));
            }
            Ok(PaymentInstructions {
                means_code: Some(Code::new("48")),
                means: last_digits.as_ref().map(|digits| {
                    PaymentMeans::Card(PaymentCard {
                        primary_account_number: Some(digits.clone()),
                        holder_name: None,
                    })
                }),
                ..PaymentInstructions::default()
            })
        }
        // UNTDID 4461 code 57, standing agreement: what the seller agreed with the intermediary.
        Payment::Intermediary { .. } => Ok(PaymentInstructions {
            means_code: Some(Code::new("57")),
            ..PaymentInstructions::default()
        }),
    }
}

/// Paid through a marketplace: it is the payee, and the means is the agreement the seller has
/// with it (annex A of XP Z12-014, case 17a).
fn paid_through(
    out: &mut en16931::Invoice,
    seller: &Seller,
    invoice: &Invoice,
    paid_on: Date,
    name: &str,
    siren: Option<&str>,
) -> Result<(), Error> {
    out.payment_terms = Some(format!(
        "Facture acquittée le {} via {}",
        french_date(paid_on),
        name.trim()
    ));
    out.payee = Some(payee(invoice, name, siren)?);
    out.payment = Some(payment_instructions(seller, invoice)?);
    Ok(())
}

fn not_paid_through(invoice: &Invoice) -> Error {
    Error::Input(format!(
        "[FX-PAYMENT] Facture {} : un paiement par intermédiaire (place de marché) se déclare sur une facture qu'il a déjà réglée : .paid(montant TTC) et .due(date du paiement).",
        invoice.number
    ))
}

/// The payment intermediary as the invoice's payee (BG-10).
fn payee(
    invoice: &Invoice,
    name: &str,
    siren: Option<&str>,
) -> Result<en16931::invoice::Payee, Error> {
    if is_blank(name) {
        return Err(Error::Input(format!(
            "[FX-PAYMENT] Facture {} : donnez le nom de l'intermédiaire de paiement, Payment::intermediary(nom, siren).",
            invoice.number
        )));
    }
    let siren = siren.map(normalize).filter(|s| !s.is_empty());
    if let Some(siren) = siren.as_deref()
        && !is_valid_siren(siren)
    {
        return Err(Error::Input(format!(
            "[FX-PAYMENT] Facture {} : « {siren} » n'est pas un SIREN valide pour l'intermédiaire de paiement.",
            invoice.number
        )));
    }
    Ok(en16931::invoice::Payee {
        name: Some(name.trim().to_owned()),
        identifier: None,
        legal_registration: siren.map(|siren| Identifier::schemed(siren, SIREN_SCHEME)),
    })
}
