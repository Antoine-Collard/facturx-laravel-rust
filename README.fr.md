<div align="center">

# facturx-laravel-rust

**La facturation électronique française pour [Laravel Rust](https://laravel.com/rust).**<br>
Des factures Factur-X / ZUGFeRD en PDF/A-3, vérifiées selon EN 16931 et les règles officielles françaises avant même d'exister,<br>
envoyées par votre plateforme agréée (AFNOR XP Z12-013), avec l'e-reporting et les statuts du cycle de vie.

[![CI](https://img.shields.io/github/actions/workflow/status/Antoine-Collard/facturx-laravel-rust/ci.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=CI)](https://github.com/Antoine-Collard/facturx-laravel-rust/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/facturx-laravel-rust?style=for-the-badge&logo=rust&color=dea584)](https://crates.io/crates/facturx-laravel-rust)
[![docs.rs](https://img.shields.io/docsrs/facturx-laravel-rust?style=for-the-badge&logo=docsdotrs)](https://docs.rs/facturx-laravel-rust)
[![MIT](https://img.shields.io/crates/l/facturx-laravel-rust?style=for-the-badge&color=blue)](LICENSE.md)

![Factur-X EN 16931](https://img.shields.io/badge/Factur--X-EN_16931-0b7285?style=flat-square)
![FNFE-MPE FR CTC 1.4.0.04](https://img.shields.io/badge/R%C3%A8gles_fran%C3%A7aises-FR_CTC_1.4.0.04_%C2%B7_0_remarque-2b8a3e?style=flat-square)
![PDF/A-3b](https://img.shields.io/badge/PDF%2FA--3b-valide_veraPDF-2b8a3e?style=flat-square)
![MSRV 1.99](https://img.shields.io/badge/MSRV-1.99-555?style=flat-square&logo=rust)

[English](README.md) · **Français**

<img src=".github/assets/invoice.png" alt="Une facture produite par facturx-laravel-rust : un PDF/A-3 Factur-X qui embarque son XML EN 16931" width="560">

<sub>Une vraie sortie de <code>cargo run --example demo</code> : le PDF porte son XML EN 16931.</sub>

</div>

---

## Sommaire

- [Pourquoi](#pourquoi)
  - [Construit sur en16931, pas à sa place](#construit-sur-en16931-pas-à-sa-place)
- [Fonctionnalités](#fonctionnalités)
- [Démarrage rapide](#démarrage-rapide)
- [Guides](#guides)
  - [Construire une facture et lire ses totaux](#construire-une-facture-et-lire-ses-totaux)
  - [Avoirs et acomptes](#avoirs-et-acomptes)
  - [Remises](#remises)
  - [Cas de TVA](#cas-de-tva)
  - [Abonnements : période, prélèvement, carte](#abonnements--période-prélèvement-carte)
  - [Places de marché, mandats, autofacturation](#places-de-marché-mandats-autofacturation)
  - [Plateforme agréée](#plateforme-agréée)
  - [E-reporting et statuts du cycle de vie](#e-reporting-et-statuts-du-cycle-de-vie)
  - [Numérotation sans trou](#numérotation-sans-trou)
  - [Archivage et envoi par mail](#archivage-et-envoi-par-mail)
  - [Factures reçues](#factures-reçues)
  - [Les règles officielles françaises](#les-règles-officielles-françaises)
  - [Mise en page](#mise-en-page)
  - [Erreurs](#erreurs)
  - [Une application complète](#une-application-complète)
- [Ce qui est vérifié](#ce-qui-est-vérifié)
- [Normes et conformité](#normes-et-conformité)
  - [Vérifiez vous-même](#vérifiez-vous-même)
- [Features Cargo](#features-cargo)
- [Pour les agents de code](#pour-les-agents-de-code)
- [Tests](#tests)
- [Périmètre](#périmètre)
- [Licence](#licence)

## Pourquoi

La réforme de la facturation électronique impose aux entreprises françaises d'échanger des
factures structurées. Factur-X est le format le plus simple à adopter : un PDF qu'un humain lit, qui
porte le XML EN 16931 qu'une plateforme lit. Le faire correctement, c'est vérifier les SIREN, écrire
les mentions obligatoires, gérer les cas de TVA, mettre les codes français dans le XML, et produire
un PDF/A-3 que les validateurs acceptent.

Ce paquet fait tout cela en un appel, dans une application [Laravel Rust](https://laravel.com/rust)
(`laravel-rust`). Une facture qui serait rejetée n'est jamais produite. L'API est en anglais ; tout
ce que lit un client ou un comptable (mentions, messages d'erreur, mail) est en français.

### Construit sur en16931, pas à sa place

Le modèle EN 16931, l'écriture du CII et le conteneur Factur-X viennent de
[`en16931`](https://crates.io/crates/en16931) et
[`en16931-formats`](https://crates.io/crates/en16931-formats), les crates Rust de référence pour
EN 16931 (environ 15 000 téléchargements chacune en décembre 2026). Ce paquet les fixe en dépendance
et ne les réécrit pas. Il ajoute la couche française, que `en16931-formats` seul vous laisse écrire :

| Avec `en16931-formats` seul, vous écrivez | Ici |
|---|---|
| Le PDF/A-3b qu'une personne lit, avec les mentions françaises | Rendu avec Typst, mentions comprises, valide pour veraPDF |
| Les règles françaises : clés SIREN et SIRET, codes BR-FR, cas de TVA, notes PMT, PMD et AAB | Vérifiées avant que la facture existe ; schematron FR CTC, 0 remarque |
| Une numérotation sans trou, sûre sous requêtes simultanées | Une séquence en base, testée sur MySQL, MariaDB et PostgreSQL |
| Le client de plateforme agréée (AFNOR XP Z12-013) | Envoi, acquittements, recherche, téléchargement, annuaire |
| L'e-reporting (flux 10) et les statuts du cycle de vie (CDAR) | Écrits, et relus |
| Avoirs, acomptes, abonnements, autofacturation, devises étrangères | Fournis |

Pour lire, convertir ou valider des fichiers UBL, CII ou ZUGFeRD sans framework ni PDF, utilisez
directement `en16931-formats`. Le PDF est rendu avec [Typst](https://typst.app), par du code adapté
de [`typst-laravel`](https://crates.io/crates/typst-laravel).

## Fonctionnalités

| Fonctionnalité | Ce que vous obtenez |
|---|---|
| 🧾 **Factur-X en un appel** | Un PDF/A-3b avec son XML CII EN 16931, rendu dans le processus par Typst, sans Chrome. |
| 📜 **Les mentions françaises, écrites pour vous** | Nature des opérations, escompte, pénalités de retard, indemnité forfaitaire de 40 € pour les clients professionnels, franchise de l'art. 293 B, autoliquidation, TVA sur les débits (aussi dans le XML, BT-8). |
| 🔎 **Vérifiée avant d'exister** | SIREN, SIRET et numéros de TVA français, les règles françaises `FR-*`, puis EN 16931. Une facture refusée répond 422 avec `?`. |
| 🔢 **Une seule source de vérité** | Totaux et TVA calculés une fois, taux par taux, en décimales exactes : le PDF affiche les nombres du XML. |
| 🧮 **Tous les documents** | Factures, avoirs, factures d'acompte et factures finales, remises par ligne ou sur toute la facture. |
| 🔁 **Abonnements** | La période de facturation et le contrat, le paiement par prélèvement SEPA (mandat, identifiant créancier) ou par carte bancaire. |
| 🏪 **Places de marché et mandats** | Payée via une place de marché (bénéficiaire BG-10), établie par un tiers sous mandat de facturation, autofacturation (389, 261, 500). Factures en toute devise, TVA en euros. |
| 📡 **Votre plateforme agréée** | L'API AFNOR XP Z12-013 (édition de juin 2026 ; plateforme agréée, ex-PDP) : envoyer, suivre l'acquittement, récupérer factures et statuts reçus, interroger l'annuaire. OAuth2 ou jeton. |
| 📊 **E-reporting et statuts** | L'e-reporting (ereporting, flux 10 : ventes B2C par jour, factures internationales, paiements) et les statuts CDAR (212 Encaissée, 210 Refusée…), conformes aux règles officielles. |
| 🗂️ **Numérotation sans trou** | `F-2026-00042`, dans votre base, sûre sous requêtes simultanées sur MySQL, MariaDB et PostgreSQL. |
| 📬 **Archivage et mail** | Le PDF rangé sur un disque Laravel, envoyé en français. |
| 📥 **Factures reçues** | Factur-X, ZUGFeRD, CII ou UBL, vérifiées selon EN 16931 et les règles françaises, et selon le schématron officiel de la FNFE-MPE avec `official-rules`. |
| 🧪 **Un fake pour les tests** | `FacturX::fake()` fait tous les contrôles et enregistre au lieu de rendre. |
| 🤖 **Prêt pour les agents de code** | Des codes d'erreur stables avec leur correction, un index `llms.txt` et un skill installable. |

## Démarrage rapide

**1. Installer**

```shell
cargo add facturx-laravel-rust             # features : `pdf` (par défaut), `database`, `official-rules`
# puis, pour prélever : FACTURX_SEPA_CREDITOR_ID dans .env (docs/subscriptions.md)
cargo add rust_decimal --features macros   # la macro dec! des exemples
```

**2. Enregistrer le provider** dans `src/app.rs` :

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(facturx_laravel_rust::FacturXServiceProvider);
    })
```

**3. Décrire le vendeur** dans `.env` (chaque variable et sa valeur par défaut : [docs/setup.md](docs/setup.md)) :

```dotenv
FACTURX_SELLER_NAME="Atelier Exemple SAS"
FACTURX_SELLER_SIREN=111111118
FACTURX_SELLER_VAT_NUMBER=FR44111111118
FACTURX_SELLER_STREET="12 rue des Lilas"
FACTURX_SELLER_POST_CODE=69003
FACTURX_SELLER_CITY="Lyon"
FACTURX_IBAN=FR7630006000011234567890189
```

**4. Émettre une facture** depuis un handler :

```rust
use laravel::container::Inject;
use facturx_laravel_rust::{Address, Customer, Date, FacturX, Invoice, InvoicePdf, Line, Nature};
use rust_decimal::dec;

pub async fn show(facturx: Inject<FacturX>) -> laravel::Result<InvoicePdf> {
    let customer = Customer::business(
        "Globex SAS",
        "222222226",
        Address::new("5 avenue des Tilleuls", "75011", "Paris"),
    );
    let invoice = Invoice::new("F-2026-00042", Date::new(2026, 12, 2)?, customer)
        .nature(Nature::Services) // obligatoire : Goods, Services ou Mixed
        .line(Line::new("Accompagnement stratégique", dec!(3), dec!(450), dec!(20)).unit("DAY"))
        .line(Line::new("Synthèse écrite", dec!(1), dec!(300), dec!(20)));

    facturx.pdf(&invoice).await
}
```

Voilà une facture Factur-X, en profil EN 16931 uniquement, avec ses mentions françaises, validée.

## Guides

Chaque guide a sa page dans `docs/` (index : [docs/llms.txt](docs/llms.txt), en anglais) et un
programme compilé dans `examples/`.

### Construire une facture et lire ses totaux

[docs/issue.md](docs/issue.md) : une facture refusée répond 422 avec `?` ; `Invoice` se désérialise
depuis du JSON.

```rust
let prepared = facturx.prepare(&invoice)?;     // tous les contrôles, une fois
let xml = facturx.xml(&invoice)?;              // le XML CII seul
let due = prepared.invoice().totals.due.into_decimal();
```

### Avoirs et acomptes

[docs/credit-notes-and-deposits.md](docs/credit-notes-and-deposits.md)

```rust
let credit_note = Invoice::credit_note("A-2026-00001", date, customer.clone(), "F-2026-00042", issue_date)
    .nature(Nature::Services)
    .line(Line::new("Remise commerciale", dec!(1), dec!(100), dec!(20)));
let deposit = Invoice::deposit("FA-2026-00001", deposit_date, customer)
    .nature(Nature::Services)
    .line(Line::new("Acompte de 30 %", dec!(1), dec!(500), dec!(20)));
// la facture finale le reprend avant TVA, taux par taux : .deducts_deposit("FA-2026-00001", deposit_date, dec!(500), dec!(20))
// jamais .paid(..) pour un acompte : la facture finale déclarerait une seconde fois la TVA de l'acompte
```

Une facture finale nomme en BG-3 toutes les factures d'acompte qu'elle reprend.

### Remises

[docs/discounts.md](docs/discounts.md)

```rust
Line::new("Conseil", dec!(3), dec!(450), dec!(20)).discount(Discount::percent(dec!(10)).reason("Remise fidélité"))
invoice.discount(Discount::percent(dec!(5)).reason("Remise partenaire")) // toute la facture, taux par taux
```

### Cas de TVA

[docs/vat-regimes.md](docs/vat-regimes.md)

| Cas | Comment |
|---|---|
| Franchise (art. 293 B) | `FACTURX_VAT_FRANCHISE=true`, toutes les lignes à 0 % |
| TVA sur les débits | `FACTURX_VAT_ON_DEBITS=true` |
| Autoliquidation (France) | `.exemption(Exemption::reverse_charge())` |
| Prestation à une entreprise ailleurs dans l'UE | `.exemption(Exemption::eu_reverse_charge())` |
| Livraison intracommunautaire de biens | `.exemption(Exemption::intra_community())`, avec `.delivered_to(address).delivered_on(date)` |
| Export | `.exemption(Exemption::export())` |

Une ligne à 0 % hors franchise doit avoir un motif : sinon le paquet la refuse.

### Abonnements : période, prélèvement, carte

[docs/subscriptions.md](docs/subscriptions.md)

```rust
let invoice = Invoice::new(number, date, customer)
    .nature(Nature::Services)
    .line(Line::new("Abonnement Pro, décembre", dec!(1), dec!(49), dec!(20)))
    .contract("ABO-0007")                       // BT-12
    .period(first_of_month, last_of_month)           // BG-14, imprimée « Période »
    .payment(Payment::direct_debit("MANDAT-0007", customer_iban)); // FACTURX_SEPA_CREDITOR_ID
// ou, débitée à la commande : .paid(total).due(charged_on).payment(Payment::card_ending("4242"))
```

| Paiement | XML | Imprimé |
|---|---|---|
| aucun, ou `Payment::Transfer` | code `58`, votre IBAN | IBAN, BIC, référence à rappeler |
| `Payment::direct_debit(mandat, iban)` | code `59`, mandat, identifiant créancier, compte | date du prélèvement, compte masqué, mandat, identifiant créancier |
| `Payment::card_ending("4242")` | code `48`, 4 derniers chiffres | « Payée par carte bancaire ···· 4242 » |
| `Payment::intermediary("Place SAS", Some(siren))` | code `57`, bénéficiaire BG-10 | « Facture acquittée le … via Place SAS » |

### Places de marché, mandats, autofacturation

[docs/marketplaces.md](docs/marketplaces.md), cas 17a, 19a et 19b de l'annexe A de XP Z12-014.

```rust
// Vendu sur une place de marché qui a encaissé : elle est le bénéficiaire.
invoice.paid(total).due(paid_on).payment(Payment::intermediary("Place SAS", Some("333333334")));
// Établie par un tiers en votre nom, sous mandat de facturation.
invoice.issued_by("Place SAS"); // « Facture établie par Place SAS au nom et pour le compte de … »
// Autofacturation : votre entreprise achète et facture pour son fournisseur, vendeur du service.
FacturX::new(supplier, settings).pdf(&invoice.self_billed()).await?; // 389, « Autofacturation »
// En dollars : le taux de la BCE le jour où la TVA est exigible ; le total de TVA est aussi donné en euros.
invoice.currency("USD").exchange_rate(dec!(1.0823));
```

Une même application peut facturer pour plusieurs vendeurs (un SaaS, une place de marché) : un
service par vendeur avec `FacturX::new(seller, settings)` au lieu de celui du `.env`, chacun avec
ses propres préfixes de numéros ([docs/setup.md](docs/setup.md#several-sellers)).

### Plateforme agréée

[docs/platform.md](docs/platform.md) : l'API AFNOR XP Z12-013 (édition de juin 2026, annexes
OpenAPI A et B en version 1.3.0), configurée par `FACTURX_PLATFORM_*`, et testée sur le bac à
sable de SUPER PDP, plateforme agréée immatriculée. Demandez à votre plateforme si elle propose
cette API : aucune règle ne l'y oblige.

```rust
let sent = platform.send(&Document::invoice(&pdf)).await?;       // POST /v1/flows, avec son SHA-256
let flow = platform.flow(&sent.flow_id).await?;                   // Pending, Ok, ou Error et pourquoi
let received = platform.search(&FlowQuery::received_invoices().updated_after(last_seen)).await?;
let bytes = platform.download(&received[0].flow_id, DocType::Original).await?;
let lines = platform.directory_lines("222222226", None).await?;   // où une entreprise reçoit
```

`laravel facturx:send <fichier>`, `facturx:flow <id>`, `facturx:received [--since=..] [--statuses]`.

### E-reporting et statuts du cycle de vie

[docs/ereporting.md](docs/ereporting.md) et [docs/statuses.md](docs/statuses.md). Certaines
plateformes construisent l'e-reporting à partir de ce que vous leur envoyez : demandez à la vôtre
avant de produire les fichiers. Le statut « Encaissée » n'est dû que pour des services dont la TVA
est exigible à l'encaissement : un vendeur de biens, ou sous option TVA sur les débits, n'en
envoie pas.

```rust
let mut report = TransactionsReport::new(declarant, sender, start, end);
report.invoice(facturx.prepare(&b2c_sale)?.invoice())?;   // cumulée dans son jour, sa catégorie, son taux
report.invoice(facturx.prepare(&to_germany)?.invoice())?; // bloc 10.1, facture par facture
let flux10 = report.xml()?;

let collected = Status::collected(prepared.invoice(), paid_on)?.platform("0042").xml()?; // 212
let refused = Status::refused(received, today, "TX_TVA_ERR", "Taux erroné").platform("0042"); // 210
```

### Numérotation sans trou

[docs/numbering.md](docs/numbering.md), feature `database` : prenez le numéro dans la transaction
qui enregistre la facture.

```rust
let invoice = db::transaction(async |_| {
    let number = facturx.next_number(Kind::Invoice, date).await?; // F-2026-00001, puis 00002...
    let invoice = Invoice::new(number, date, customer).nature(Nature::Services).line(line);
    facturx.prepare(&invoice)?; // refusée : annulée, le numéro est rendu
    db::table("invoices").insert(values! { number: invoice.number.clone(), order_id: order_id }).await?;
    Ok(invoice)
})
.await?;
```

### Archivage et envoi par mail

[docs/archive-and-mail.md](docs/archive-and-mail.md)

```rust
let path = facturx.archive(&pdf).await?;         // factures/2026/F-2026-00042.pdf, refusé s'il existe déjà
facturx.mail(&pdf, "compta@globex.fr").await?;   // le PDF en pièce jointe, en français
```

### Factures reçues

[docs/receive.md](docs/receive.md) : Factur-X, ZUGFeRD, CII ou UBL ; ou
`laravel facturx:check storage/inbox/facture.pdf`.

```rust
let inspection = FacturX::inspect(&bytes);
println!("{inspection}"); // le rapport EN 16931, puis les remarques françaises avec leurs codes
let acceptable = inspection.is_acceptable();
```

### Les règles officielles françaises

Feature `official-rules` : le schématron FR CTC 1.4.0.04 de la FNFE-MPE (XP Z12-012) sur les
factures reçues, en Rust pur avec [`einvoice-validator`](https://crates.io/crates/einvoice-validator),
sans Java. La FNFE-MPE n'en autorise pas la redistribution : les règles se téléchargent une fois,
contrôlées par une empreinte SHA-256 épinglée.

```shell
laravel facturx:rules                          # une fois, au déploiement
laravel facturx:check --official facture.pdf
```

```rust
let inspection = OfficialRules::load()?.inspect(&bytes); // ou injectez OfficialRules
```

La FNFE-MPE publie ces règles en XSLT compilé pour Saxon. La CI les exécute avec Saxon-HE et avec
`einvoice-validator` sur les factures de conformité et sur des variantes cassées une règle française
à la fois, et exige les mêmes remarques des deux, règle par règle.

### Mise en page

[docs/issue.md](docs/issue.md) : `laravel facturx:template` copie le gabarit Typst dans
`resources/pdf/facturx/invoice.typ`, et c'est ensuite cette copie qui est rendue.

### Erreurs

[docs/errors.md](docs/errors.md) : chaque message commence par un code stable (`[FX-NO-LINES]`,
`[FR-BUYER-SIREN]`, `Error::code()`) et une remarque française se termine par une ligne
`À faire :`, pour qu'une personne ou un agent corrige la facture et recommence.

### Une application complète

[demo/](demo/) : une boutique Laravel Rust sur SQLite qui facture ses commandes avec ce paquet.
Elle émet la facture de chaque commande une seule fois avec un numéro sans trou, archive le PDF,
l'envoie à la plateforme agréée, déclare « Encaissée » une facture de services payée, et rapatrie
les factures des fournisseurs et les statuts du cycle de vie. Ses tests simulent la plateforme.

## Ce qui est vérifié

Des règles françaises, en plus des règles EN 16931 d'`en16931`. Une facture émise les respecte
toutes ; une facture reçue toutes sauf `FR-CREDIT-NOTE`, quand son vendeur ou son acheteur est
français.

| Code | Règle |
|---|---|
| `FR-SELLER-SIREN` | Présent (BT-30, schéma `0002`), avec une clé de contrôle valide |
| `FR-SELLER-SIRET` | Valide (BT-29, schéma `0009`) et de ce SIREN |
| `FR-SELLER-VAT` | Présent sur une facture qui facture de la TVA, avec la bonne clé et le bon SIREN |
| `FR-BUYER-SIREN` | Un client professionnel français en a un valide |
| `FR-BUYER-VAT` | Le numéro de TVA français du client a la bonne clé et le bon SIREN |
| `FR-DUE-DATE` | Une facture avec un montant dû indique son échéance ou ses conditions de paiement (ne peut se déclencher que sur une facture reçue : une facture émise en a toujours une) |
| `FR-FRANCHISE` | Une facture en franchise ne facture pas de TVA |
| `FR-CREDIT-NOTE` | Un avoir cite la facture qu'il corrige et sa date |
| `FR-CURRENCY` | Une facture dans une autre devise donne son total de TVA en euros (BT-6, BT-111) |
| `FR-NUMBER`, `FR-VAT-RATE`, `FR-DECIMALS`, `FR-DATE` | Le format du numéro, les taux de TVA, les décimales des quantités et des prix, les années |
| `FR-SELLER-ADDRESS`, `FR-BUYER-ADDRESS` | Les adresses électroniques (schéma 0225, à partir du SIREN) du flux B2B français |

Ce sont les contrôles propres à ce paquet, pas tout le schématron « BR-FR » du flux français (publié
par la FNFE-MPE avec la norme XP Z12-012). Ce que vous émettez est aussi validé contre ce schématron
en CI (ci-dessous). `FacturX::inspect` vérifie une facture reçue avec les règles `FR-*` seulement ;
avec la feature `official-rules`, `OfficialRules::inspect` lui applique aussi le schématron FR CTC
1.4.0.04.

## Normes et conformité

- EN 16931-1:2017+A1:2019, embarqué en profil Factur-X EN 16931 (`factur-x.xml`,
  `/AFRelationship /Alternative`, métadonnées XMP Factur-X) dans un PDF/A-3b.
- Les factures émises portent ce qu'exige le flux B2B français (schématron FNFE-MPE « BR-FR Flux 2 »,
  XP Z12-012) : adresses électroniques BT-34 et BT-49 (schéma 0225), la note de traitement `BAR`
  (`B2B`, `B2BINT`, `B2C`), le cadre de facturation BT-23 (`B1`/`S1`/`M1`, `B2`/`S2`/`M2` déjà payée,
  `B4`/`S4`/`M4` après acompte), et les mentions `AAB`, `PMD` et `PMT` en notes EN 16931 (BT-22).
- Validé en CI, un PDF par cas, sans aucune remarque :

  | Validateur | Ce qu'il vérifie |
  |---|---|
  | [Mustang](https://github.com/ZUGFeRD/mustangproject) 2.26.0 | veraPDF (PDF/A-3b), le schématron Factur-X 1.09.2, BR-FR Flux 2 v1.3.0 |
  | [einvoice-validator](https://crates.io/crates/einvoice-validator) 0.4.0 | La version en vigueur depuis octobre 2026 : le schématron FR CTC 1.4.0.04 de la FNFE-MPE (jeux `fr-ctc-factur-x-en16931` et `fr-ctc-cii-en16931`) |
  | [Saxon-HE](https://www.saxonica.com/) 12.10 | Les mêmes feuilles FR CTC, exécutées par le moteur pour lequel elles sont compilées : ses remarques doivent être celles d'einvoice-validator, sur ces factures et sur des variantes cassées une règle française à la fois |

  Les cas : la facture de démonstration ci-dessus, des biens livrés, biens et services mêlés, La
  Réunion, un particulier, un avoir, un acompte, un avoir sur acompte, une facture finale après un
  puis après deux acomptes, la franchise, une livraison intracommunautaire, une autoliquidation
  intra-UE, une autoliquidation française, la TVA sur les débits, une facture déjà payée, un
  abonnement prélevé, un abonnement payé par carte, une facture payée via une place de marché, une
  facture établie sous mandat, une autofacture et un avoir autofacturé.
- Les fichiers d'e-reporting (flux 10) et les statuts (CDAR) passent les jeux FR CTC 1.4.0.04
  `fr-ctc-flux10` et `fr-ctc-cdar` (qui vérifie aussi le XSD CDAR D22B) sans aucune anomalie, en CI ;
  les fichiers du flux 10 passent aussi le XSD de la DGFiP (spécifications externes v3.2).
- Le client de plateforme suit l'OpenAPI de XP Z12-013, édition de juin 2026 (annexes A et B,
  version 1.3.0, telles que la FNFE-MPE les publie) ; il est testé contre une plateforme simulée
  d'après elles, et a tourné sur le bac à sable de SUPER PDP, plateforme agréée immatriculée : une
  facture envoyée, acceptée, reçue et relue par l'acheteur, ses statuts de refus (210) et
  d'encaissement (212) acceptés, et l'annuaire lu
  ([docs/platform.md](docs/platform.md#tested-on-a-real-platform)).

### Vérifiez vous-même

- **Chaque version porte sa preuve.** Chaque version est publiée par GitHub Actions depuis son tag,
  et seulement une fois que tous les documents qu'elle émet ont passé les validateurs ci-dessus.
  La [release](https://github.com/Antoine-Collard/facturx-laravel-rust/releases/latest) joint
  `validation-reports-vX.Y.Z.zip` : chaque PDF, XML, fichier d'e-reporting et statut validé, le
  rapport de chaque validateur sur chacun, et un `SUMMARY.md`. Les notes de la release renvoient à
  l'exécution du workflow qui les a produits, dont les journaux sont publics.
- **Les rapports sont signés par l'exécution qui les a produits.** À partir de la version 0.5.3, le
  zip porte une attestation de provenance GitHub :
  `gh attestation verify validation-reports-vX.Y.Z.zip --repo Antoine-Collard/facturx-laravel-rust`
  prouve qu'il sort du workflow de publication, depuis le tag, et n'a pas été fait à la main.
- **Chaque commit les repasse** :
  [exécutions de la CI](https://github.com/Antoine-Collard/facturx-laravel-rust/actions/workflows/ci.yml),
  Mustang, FR CTC et Saxon-HE compris.
- **Ce que sert crates.io, c'est ce commit** : le paquet est publié par la publication de
  confiance de crates.io, depuis le commit tagué et non depuis la machine de quelqu'un
  ([workflow](https://github.com/Antoine-Collard/facturx-laravel-rust/blob/main/.github/workflows/release.yml)).
- **Lancez-les vous-même** avec `.github/validation-reports.sh <dossier>` depuis un clone : il faut
  `einvoice-validate`, Java 21, Mustang et Saxon-HE, comme le workflow les installe.

## Features Cargo

| Feature | Par défaut | Active |
|---|---|---|
| `pdf` | oui | `FacturX::pdf`, `pdf_with`, `archive`, `mail`, `InvoicePdf` et le rendu Typst |
| `database` | non | `FacturX::next_number` et la migration de la table `facturx_sequences` |
| `official-rules` | non | `OfficialRules` et `laravel facturx:rules` : les règles officielles françaises sur les factures reçues |

Sans `pdf`, il reste `prepare`, `xml`, `embed` et `inspect`. Une application qui ne fait que
recevoir des factures n'a pas besoin du rendu : `default-features = false, features = ["official-rules"]`.

## Pour les agents de code

Le paquet fournit sa documentation aux agents de code :

```shell
laravel facturx:skill   # installe le skill dans .agents/skills/factur-x-invoicing
laravel facturx:docs    # affiche où est la doc de cette version, et son index
```

## Tests

```rust
let facturx = app.swap(FacturX::fake());
app.post("/orders/7/invoice").await.assert_ok();
facturx.assert_issued(|invoice| invoice.customer.name == "Globex SAS");
```

Un fake fait tous les contrôles, enregistre la facture au lieu de la rendre, et numérote en mémoire.
Simuler le disque et le mailer, tester la vraie numérotation sur SQLite en mémoire, et les notes sur
`TestResponse` : [docs/testing.md](docs/testing.md).

```shell
cargo test --all-features
cargo run --example demo --all-features   # écrit un PDF et un PNG d'exemple dans target/demo
```

## Périmètre

Il produit, vérifie et envoie factures, e-reporting et statuts. Hors périmètre : les profils
MINIMUM, BASIC et EXTENDED (ni affactureur, ni plusieurs bénéficiaires, ni tiers facturant
structuré), et les plateformes qui n'ont que leur propre API. La liste complète est dans
[docs/setup.md](docs/setup.md).

## Licence

MIT
