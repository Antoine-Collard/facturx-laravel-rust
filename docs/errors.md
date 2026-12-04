# Error codes

Every error message starts with a stable code in brackets and ends with what to do. `Error::code()`
returns the `FX-` code; for a refused invoice (`FX-FRENCH`) each finding inside carries its own `FR-`
code, and for `FX-EN16931` each line of the report carries the EN 16931 rule (`BR-…`).

A refused invoice (`Error::French`, `Error::En16931`, `Error::Input`) answers **422** in a web handler;
configuration, template, rendering, archive and mail errors answer 500.

## Refused invoices

| Code | Meaning | What to do |
|---|---|---|
| `FX-FRENCH` | The invoice breaks French rules; the `FR-` findings follow | Fix each finding below, then retry |
| `FX-EN16931` | The invoice breaks EN 16931; the report follows | Fix each rule of the report |
| `FX-INPUT` | A value cannot be represented and has no more precise code | Read the message; it names the field |
| `FX-NO-LINES` | The invoice has no line | Add `.line(Line::new(..))` |
| `FX-NATURE` | The document does not say whether it sells goods, services or both | Add `.nature(Nature::Goods)`, `Nature::Services` or `Nature::Mixed` |
| `FX-BLANK` | The customer's name or a line's description is blank | Fill it in |
| `FX-TEXT` | A text holds a control character XML cannot carry | Remove it |
| `FX-CUSTOMER-EMAIL` | A customer outside the e-invoicing directory (private person, business abroad, in French Guiana or Mayotte) has no e-mail, which the invoice must carry as its electronic address (BT-49, BR-FR-12) | Add `.email(..)` to the customer |
| `FX-KIND` | The document carries what its kind cannot: `paid`, `due_date` or `payment` on a credit note, `corrects` on an invoice | Remove it; correct an invoice with a credit note |
| `FX-NUMBER` | A decimal in JSON is not a number | Write `12.5` or `"12.5"`, with a point, no space or symbol |
| `FX-DATE` | An optional date in JSON is not a date | Write it `YYYY-MM-DD`, or leave it empty |
| `FX-NOTE-SUBJECT` | A coded note has no code, a code the package writes itself (`AAB`, `PMD`, `PMT`, `BAR`), or the code of another coded note | Use `.early_payment_discount(..)` or `FACTURX_LATE_PENALTIES`, or join the texts of one code in one note |
| `FX-AMOUNT` | An amount cannot be represented | Check the decimals and the size of the amount |
| `FX-ADDRESS` | An address is refused, or is incomplete: street, post code and city in France, the city abroad | Check street, post code, city and the ISO 3166-1 alpha-2 country code |
| `FX-LINE-OVERFLOW` | A line amount is too large to compute | Check `quantity` and `unit_price` |
| `FX-TOTALS` | The totals cannot be computed | Check quantities, prices, rates, discounts and `paid` |
| `FX-VAT-RANGE` | A VAT rate is outside 0 to 100 | Use a percentage: 20 for 20 % |
| `FX-VAT-FRANCHISE-RATE` | A line has a rate under `FACTURX_VAT_FRANCHISE=true` | Set the rate to 0, or leave the franchise |
| `FX-VAT-NO-EXEMPTION` | A line at 0 % has no exemption outside the franchise | Add `.exemption(..)` |
| `FX-EXEMPTION-CATEGORY` | The exemption category is unknown | Use `E`, `AE`, `K`, `G` or `O` |
| `FX-EXEMPTION-CODE` | The VATEX code is not a French or European one, which Factur-X refuses | Use a `VATEX-FR-…` or `VATEX-EU-…` code, or none |
| `FX-EXEMPTION-UNUSED` | An exemption is set but no line is at 0 %, or the seller is under the franchise | Set the exempt lines to 0 %, or remove `.exemption(..)` |
| `FX-EXEMPTION-REASON` | An exemption has no mention | Write the provision that exempts, or « Autoliquidation » |
| `FX-EXEMPTION-NATURE` | An intra-community supply or an export (`K`, `G`) on an invoice of services | Use `Exemption::eu_reverse_charge()` for a service, or fix `.nature(..)` |
| `FX-EXEMPTION-DELIVERY` | An intra-community supply without a delivery address | Add `.delivered_to(address)` and `.delivered_on(date)` |
| `FX-DISCOUNT-SHAPE` | A discount has both or neither of percentage and amount | Use `Discount::percent` or `Discount::amount` |
| `FX-DISCOUNT-RANGE` | A discount is negative or exceeds its base | Reduce it |
| `FX-DISCOUNT-MULTI-RATE` | A fixed discount on the whole invoice spans several VAT rates | Use a percentage, or discount a line |
| `FX-PAID` | `paid` is zero or negative | Remove `.paid(..)` or give a positive amount |
| `FX-DEPOSIT-AMOUNT` | A deposit taken back is zero or negative | Give what the deposit invoice charged at that rate, before VAT |
| `FX-DEPOSIT-EXCEEDS` | At a VAT rate, the base is negative: deposits taken back or negative lines exceed what is sold | Check each deposit's amount before VAT and its rate, and negative quantities |
| `FX-DEPOSIT-KIND` | A document other than a final invoice takes deposits back | Take deposits back on `Invoice::new` only |
| `FX-PAID-EXCEEDS` | `paid` exceeds the total including VAT | Check `paid`, an amount including VAT |
| `FX-PAID-DATE` | An invoice paid in full gives no payment date, or one after its own date | Give the date it was paid with `.due(date)` |
| `FX-DUE-DATE-ORDER` | The due date precedes the invoice date | Fix one of them, or remove `.due(..)` |
| `FX-DUE-DATE-RANGE` | The computed due date is out of range | Check the issue date and `FACTURX_PAYMENT_DAYS` |
| `FX-DUE-DATE-LIMIT` | A French business customer would pay later than the law allows: 60 days after the invoice, or 45 days end of month (Code de commerce, art. L441-10) | Shorten `.due(..)` or `FACTURX_PAYMENT_DAYS`, or add `.derogatory_payment_term()` when a sector derogation (art. L441-11) applies and the contract states it |
| `FX-IBAN` | The IBAN is invalid | Fix `FACTURX_IBAN`, or the `Seller::iban` field when the service is built in code |
| `FX-EXCHANGE-RATE` | An invoice in another currency without its exchange rate, a rate on an invoice in euros, or a rate that is not positive | Give `.exchange_rate(rate)`, the units of the currency for one euro, last published by the ECB on the day the VAT is due; or remove it |
| `FX-PERIOD` | The period ends before it starts | Fix `.period(start, end)` |
| `FX-PAYMENT` | A transfer without the seller's account; a direct debit on an invoice with nothing left to pay; a payment through an intermediary on an invoice not paid in full, without the intermediary's name, or with a wrong SIREN | Set `FACTURX_IBAN`; remove the direct debit, or `paid`; for a marketplace give `.paid(total)`, `.due(payment date)` and `Payment::intermediary(name, siren)` |
| `FX-CREDITOR-ID` | A direct debit without a valid SEPA creditor identifier for the seller | Set `FACTURX_SEPA_CREDITOR_ID`, as the bank assigned it |
| `FX-MANDATE` | A direct debit without its mandate reference | Give the mandate the customer signed: `Payment::direct_debit(mandate, iban)` |
| `FX-DEBTOR-IBAN` | The account to debit is not a valid IBAN | Give the IBAN of the customer's mandate |
| `FX-CARD` | The card is not given by its last four digits | Give `Payment::card_ending("4242")`, never the full number |
| `FX-SELF-BILLED` | A self-billed document that cannot be: to a customer without a SIREN, a credit note on a deposit (no self-billed type exists), or self-billed and issued by a third party at once; or `.issued_by("")` | Self-billing is between French businesses; issue an ordinary self-billed credit note; keep `.self_billed()` or `.issued_by(..)`, not both |

## Configuration and boot

| Code | Meaning | What to do |
|---|---|---|
| `FX-SELLER` | The seller is not configured | Set the missing `FACTURX_SELLER_*` variables, or build the service with `FacturX::new` |
| `FX-BOOT-SIREN` | `FACTURX_SELLER_SIREN` has a wrong check digit | Fix it in `.env` |
| `FX-BOOT-SIRET` | `FACTURX_SELLER_SIRET` is wrong or not of that SIREN | Fix it in `.env` |
| `FX-BOOT-IBAN` | `FACTURX_IBAN` has a wrong checksum | Fix it in `.env` |
| `FX-BOOT-CREDITOR-ID` | `FACTURX_SEPA_CREDITOR_ID` is not a SEPA creditor identifier with a valid check | Fix it in `.env`, as the bank assigned it, or remove it |
| `FX-BOOT-ADDRESS` | `FACTURX_SELLER_ELECTRONIC_ADDRESS` is neither the SIREN nor the SIREN followed by `_` (`SIREN_SUFFIXE`…), or has a forbidden character | Fix it in `.env`, or remove it to use the SIREN |
| `FX-BOOT-PREFIX` | A `FACTURX_*_PREFIX` has more than 24 characters, or one outside letters, digits and `+ - _ /` | Fix it in `.env` |
| `FX-TEMPLATE-ROOT` | A custom template is set but `resources/pdf` is unknown | Call `FacturX::with_resources(path)`, or reset `FACTURX_TEMPLATE` |
| `FX-TEMPLATE-MISSING` | The configured template does not exist | Run `laravel facturx:template`, or fix `FACTURX_TEMPLATE` |
| `FX-TEMPLATE-EXISTS` | `facturx:template` found a published template | Edit it, or delete it to republish |

## Numbering, archive, mail, embedding, commands

| Code | Meaning | What to do |
|---|---|---|
| `FX-NUMBERING` | `next_number` failed | Run `laravel migrate` if `facturx_sequences` is missing; on MariaDB, use a `mariadb://` URL |
| `FX-PREFIX` | `next_number` was given a prefix the French rules refuse | Fix `Settings.prefixes`: 24 characters at most, letters, digits and `+ - _ /` |
| `FX-ARCHIVE-DISK` | The archive disk is not configured or fails | Check `FACTURX_DISK` and the storage configuration |
| `FX-ARCHIVE-EXISTS` | The invoice is already archived | Issue a credit note and a new invoice |
| `FX-MAIL` | Sending the invoice failed | Check the address and the mailer configuration |
| `FX-EMBED` | The PDF cannot carry the invoice | Give a PDF/A-3 that is not encrypted and has no invoice yet |
| `FX-CHECK` | `facturx:check` refused the invoice | Read the findings printed above |
| `FX-CHECK-READ` | `facturx:check` cannot read the file | Give the path of a Factur-X PDF, or a CII or UBL XML |
| `FX-RULES-FEATURE` | `facturx:check --official` without the feature `official-rules` | Enable the feature in `Cargo.toml`, then run `laravel facturx:rules` |
| `FX-RULES-MISSING` | Feature `official-rules`: the official French rules were never fetched into the cache | Run `laravel facturx:rules`, or call `OfficialRules::fetch()` |
| `FX-RULES` | Feature `official-rules`: the rules cannot be downloaded, or a cached file is not the published one | Rerun `laravel facturx:rules`; if it persists, clear the cache with `einvoice-validate rules clear` |
| `FX-SKILL-EXISTS` | `facturx:skill` found the skill already installed | Rerun with `--force` |
| `FX-DOCS` | `facturx:docs` does not find the `docs` folder | Run `cargo fetch`, or read docs.rs/facturx-laravel-rust |

## Plateforme agréée

| Code | Meaning | What to do |
|---|---|---|
| `FX-PLATFORM-CONFIG` | The platform is not configured: no Flow Service URL, no credentials, or no Directory Service for a directory search | Set `FACTURX_PLATFORM_FLOW_URL` and `FACTURX_PLATFORM_TOKEN`, or the token URL, client id and secret (see `platform.md`) |
| `FX-PLATFORM-AUTH` | The platform refuses the credentials (401, 403, or no token from the token URL) | Check the token, or the OAuth2 client the platform gave you |
| `FX-PLATFORM` | The platform cannot be reached, refuses the request (its `errorCode` follows), or answers outside XP Z12-013 | Read its error code; check `FACTURX_PLATFORM_FLOW_URL` |
| `FX-PLATFORM-SEARCH` | A flow search finds more than 10,000 flows, or a directory search more than 10,000 lines | Narrow it: `FlowQuery::updated_after(..)`, or a SIRET for the directory |
| `FX-PLATFORM-SYNTAX` | The file to send is none of a PDF, CII, UBL, CDAR or e-reporting XML | Send a Factur-X PDF, an invoice, a status or a report |
| `FX-PLATFORM-READ` | `facturx:send` cannot read the file | Give the path of the file |

## E-reporting and statuses

| Code | Meaning | What to do |
|---|---|---|
| `FX-REPORT-SCOPE` | The invoice is not for e-reporting: between two businesses established in France (e-invoiced), not the declarant's, or of a type the report does not take | Send it as an invoice; report only the declarant's B2C and international operations |
| `FX-REPORT-MIXED` | A B2C sale of goods and services together, added with `invoice` | Add it with `mixed_sale(&invoice, \|line\| nature)` |
| `FX-REPORT-PERIOD` | An operation outside the report's period, an end not after the start, or a report made before its period ends | Report it in its period; a report is made after the period ends |
| `FX-REPORT-RATE` | A VAT rate France does not have | Use 0, 0.9, 1.05, 1.75, 2.1, 5.5, 7, 8.5, 9.2, 9.6, 10, 13, 19.6, 20 or 20.6 |
| `FX-REPORT-AMOUNT` | A payment that is not positive, without amount, or of an invoice not in euros given as a whole | Declare the amounts received in euros; correct a refund with a corrective report |
| `FX-REPORT-ID` | The report id is longer than 50 characters or has other characters than letters, digits, space and `+ _ / -` | Give another id, or let the package make it |
| `FX-REPORT-PLATFORM` | The platform's registration number is not 4 characters | Set `FACTURX_PLATFORM_ID` as the platform gave it |
| `FX-REPORT-SIREN` | The declarant's SIREN is not valid | Fix it |
| `FX-REPORT-PARTY` | The declarant or the platform has no name | Give it |
| `FX-REPORT-EMPTY` | The report holds nothing | Report nothing: no report is due without an operation |
| `FX-STATUS-PLATFORM` | A status without the platform's 4-character registration number | `.platform(id)`, `FACTURX_PLATFORM_ID` |
| `FX-STATUS-PARTY` | A status on an invoice whose seller or buyer has no SIREN | Statuses go between French businesses |
| `FX-STATUS-ADDRESS` | The invoice does not carry the electronic address of the party the status goes to | Use the invoice as issued, with BT-34 and BT-49 |
| `FX-STATUS-REASON` | A refusal, dispute, suspension or partial approval without a reason of its list, or without a comment | Give a reason code of the status (`TX_TVA_ERR`, `DOUBLON`…) and a comment |
| `FX-STATUS-AMOUNT` | A collection without an amount per rate, of an invoice not in euros given as a whole, or at a rate France does not have | Give `Status::collected_amounts(invoice, date, &[(rate, amount)])` in euros |
| `FX-STATUS-READ` | `Received::read` was given a document that is not a CDAR status, or one that names no invoice or no status code | Read the flows the platform lists as statuses (`FlowQuery::received_statuses`) |

## French findings

| Code | Rule |
|---|---|
| `FR-SELLER-SIREN` | The seller SIREN is present (BT-30, scheme 0002) and its check digit valid |
| `FR-SELLER-SIRET` | The seller SIRET is valid (BT-29, scheme 0009) and belongs to that SIREN |
| `FR-SELLER-VAT` | The seller VAT number is present on an invoice that charges VAT and on a reverse charge, an intra-community supply or an export, its key and SIREN right |
| `FR-BUYER-SIREN` | A French business customer has a valid SIREN |
| `FR-BUYER-VAT` | The customer's French VAT number has the right key and SIREN |
| `FR-DUE-DATE` | An invoice with an amount due states its due date or payment terms; only fires on received invoices |
| `FR-CREDIT-NOTE` | A credit note cites the invoice it corrects with its date (BT-25, BT-26; BR-FR-CO-05); checked on issued credit notes |
| `FR-CURRENCY` | An invoice in another currency than the euro gives its VAT total in euros (BT-6, BT-111; BR-FR-CO-12). An invoice you issue gets them from `.exchange_rate(..)` |
| `FR-DECIMALS` | Quantities have at most 4 decimals and net unit prices 6 (BR-FR-DEC-02, BR-FR-DEC-03) |
| `FR-DATE` | Every date falls between 2000 and 2099: invoice, VAT point, due, delivery, and the invoices cited (BR-FR-03) |
| `FR-FRANCHISE` | An invoice under the franchise charges no VAT |
| `FR-NUMBER` | The invoice number and the invoices it references have at most 35 characters among letters, digits and `+ - _ /` (BR-FR-01, BR-FR-02) |
| `FR-VAT-RATE` | Every VAT rate is one the French flow accepts: 0, 10, 13, 20, 8.5, 19.6, 2.1, 5.5, 7, 20.6, 1.05, 0.9, 1.75, 9.2, 9.6 (BR-FR-16) |
| `FR-SELLER-ADDRESS` | The seller electronic address (BT-34) is present; with scheme 0225 it is the SIREN or the SIREN followed by `_` (`SIREN_SIRET`, `SIREN_SUFFIXE`…, XP Z12-014 annex A) and uses letters, digits and `+ - _ /` (BR-FR-13, BR-FR-23); at most 125 characters (BR-FR-25) |
| `FR-BUYER-ADDRESS` | A B2B customer has an electronic address (BT-49) of scheme 0225 that is its SIREN or its SIREN followed by `_` (BR-FR-12, BR-FR-21); at most 125 characters (BR-FR-25) |

The `BR-FR-…` references are the rules of the French B2B flow (FNFE-MPE schematron "BR-FR Flux 2",
XP Z12-012). The Mustang validator 2.26.0 applies its v1.3.0 of 2026-02-16; the version in force
since October 2026 is v1.4.0.04.

A reverse-charge exemption carries the VATEX code `VATEX-FR-AE` (in France) or `VATEX-EU-AE` (a
service to a business in another EU country), which are not error codes.
