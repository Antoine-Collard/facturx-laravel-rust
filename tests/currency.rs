//! An invoice in another currency than the euro gives its VAT total in euros (BR-FR-CO-12).

mod common;

use common::{assert_reads_back_valid, facturx, single_line};
use facturx_laravel_rust::Error;
use rust_decimal::dec;

fn input_error(invoice: &facturx_laravel_rust::Invoice) -> String {
    match facturx().prepare(invoice).unwrap_err() {
        Error::Input(message) => message,
        other => panic!("expected an input error, got {other}"),
    }
}

#[test]
fn an_invoice_in_dollars_gives_its_vat_in_euros_at_the_ecb_rate() {
    // 1 000 USD at 20 %: 200 USD of VAT, 200 / 1.0823 = 184.791… EUR.
    let invoice = single_line("F-2026-00300", dec!(1000))
        .currency("USD")
        .exchange_rate(dec!(1.0823));
    let prepared = facturx().prepare(&invoice).unwrap();
    let xml = prepared.xml();

    assert!(
        xml.contains("<ram:InvoiceCurrencyCode>USD</ram:InvoiceCurrencyCode>"),
        "{xml}"
    );
    assert!(
        xml.contains("<ram:TaxCurrencyCode>EUR</ram:TaxCurrencyCode>"),
        "{xml}"
    );
    assert!(
        xml.contains(r#"<ram:TaxTotalAmount currencyID="EUR">184.79</ram:TaxTotalAmount>"#),
        "{xml}"
    );
    assert!(
        xml.contains(r#"<ram:TaxTotalAmount currencyID="USD">200.00</ram:TaxTotalAmount>"#),
        "{xml}"
    );
    let totals = &prepared.view().totals;
    assert_eq!(totals.vat, "200,00\u{a0}USD");
    assert_eq!(totals.vat_in_euros, "184,79\u{a0}€ (1\u{a0}€ = 1,0823 USD)");
    assert_reads_back_valid(&prepared);
}

#[test]
fn a_foreign_currency_needs_its_rate_and_the_euro_none() {
    let dollars = single_line("F-2026-00301", dec!(1000)).currency("USD");
    assert!(input_error(&dollars).starts_with("[FX-EXCHANGE-RATE]"));

    let euros = single_line("F-2026-00302", dec!(1000)).exchange_rate(dec!(1));
    assert!(input_error(&euros).starts_with("[FX-EXCHANGE-RATE]"));

    let negative = dollars.exchange_rate(dec!(-1));
    assert!(input_error(&negative).starts_with("[FX-EXCHANGE-RATE]"));
}

#[test]
fn an_invoice_in_euros_carries_no_accounting_currency() {
    let prepared = facturx()
        .prepare(&single_line("F-2026-00303", dec!(1000)))
        .unwrap();
    assert!(!prepared.xml().contains("TaxCurrencyCode"));
    assert_eq!(prepared.view().totals.vat_in_euros, "");
}
