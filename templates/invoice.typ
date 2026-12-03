// Factur-X invoice template of facturx-laravel-rust.
//
// Every value arrives formatted from Rust (see `facturx_laravel_rust::view::View`): amounts, dates,
// rates and mentions. This file only lays them out, so the PDF cannot disagree with the XML that
// is embedded into it afterwards. Optional values are empty strings or empty lists.
#let f = cbor("data.cbor")

#let muted = luma(95)
#let rule = luma(200)
#let label(body) = text(7.5pt, fill: muted, tracking: 0.06em, weight: "medium", upper(body))
#let lines(items) = items.join(linebreak())

#set document(title: f.title + " " + f.number, author: f.seller.name)
#set text(lang: "fr", size: 9.5pt)
#set par(leading: 0.55em)
#set page(
  paper: "a4",
  margin: (x: 1.9cm, top: 1.8cm, bottom: 2.4cm),
  footer: context {
    set text(7pt, fill: muted)
    line(length: 100%, stroke: 0.4pt + rule)
    v(-0.4em)
    grid(
      columns: (1fr, auto),
      f.seller.legal,
      [#counter(page).display() / #counter(page).final().first()],
    )
  },
)

// Seller and document.
#grid(
  columns: (1fr, auto),
  column-gutter: 1.5em,
  [
    #text(15pt, weight: "bold", f.seller.name) \
    #lines(f.seller.address)
    #if f.seller.contact.len() > 0 [ \ #lines(f.seller.contact)]
    #if f.seller.ids.len() > 0 [ \ #text(8pt, fill: muted, f.seller.ids.join(" · "))]
  ],
  align(right, grid(
    columns: 2,
    column-gutter: 1em,
    row-gutter: 0.6em,
    align: (right, right),
    grid.cell(colspan: 2, text(20pt, weight: "bold", upper(f.title))),
    label[Numéro], strong(f.number),
    label[Date], f.date,
    ..if f.delivery_date != "" { (label(f.delivery_label), f.delivery_date) },
    ..if f.period != "" { (label[Période], f.period) },
    ..if f.due_date != "" {
      (label(if f.paid_in_full { "Payée le" } else { "Échéance" }), f.due_date)
    },
    ..if f.purchase_order != "" { (label[Commande], f.purchase_order) },
    ..if f.contract != "" { (label[Contrat], f.contract) },
    ..if f.corrects != "" { (label[Corrige la facture], f.corrects) },
  )),
)

#v(1.1cm)

// Customer, and delivery when it differs.
#grid(
  columns: (1fr, 1fr),
  column-gutter: 1.5em,
  block(width: 100%, inset: 10pt, stroke: 0.5pt + rule, radius: 3pt)[
    #label[Facturé à] \
    #strong(f.customer.name) \
    #lines(f.customer.address)
    #if f.customer.ids.len() > 0 [ \ #text(8pt, fill: muted, f.customer.ids.join(" · "))]
    #if f.customer.contact.len() > 0 [ \ #text(8pt, fill: muted, lines(f.customer.contact))]
  ],
  if f.delivery.len() > 0 {
    block(width: 100%, inset: 10pt, stroke: 0.5pt + rule, radius: 3pt)[
      #label[Livré à] \
      #lines(f.delivery)
    ]
  },
)

#v(0.9cm)

// Lines.
#table(
  columns: (1fr, auto, auto, auto, auto),
  align: (left, right, right, right, right),
  inset: (x: 5pt, y: 6pt),
  stroke: (x, y) => if y == 0 { (bottom: 0.7pt) } else { (bottom: 0.3pt + rule) },
  table.header(label[Désignation], label[Qté], label[PU HT], label[TVA], label[Total HT]),
  ..f.lines.map(l => (
    if l.discount == "" { l.description } else [#l.description \ #text(8pt, fill: muted, l.discount)],
    l.quantity,
    l.unit_price,
    l.vat_rate,
    l.total,
  )).flatten(),
)

#v(0.5cm)

// VAT breakdown and totals.
#grid(
  columns: (1fr, 8cm),
  column-gutter: 2em,
  table(
    columns: (auto, auto, auto),
    align: (left, right, right),
    inset: (x: 5pt, y: 5pt),
    stroke: (x, y) => if y == 0 { (bottom: 0.5pt + rule) },
    table.header(label[TVA], label[Base HT], label[Montant TVA]),
    ..f.vat.map(v => (v.rate, v.base, v.amount)).flatten(),
  ),
  grid(
    columns: (1fr, auto),
    column-gutter: 1em,
    row-gutter: 0.75em,
    align: (left, right),
    ..if f.totals.discounts.len() > 0 { ([Total lignes HT], f.totals.lines) },
    ..f.totals.discounts.map(d => (d.label, d.amount)).flatten(),
    [Total HT], f.totals.net,
    [Total TVA], f.totals.vat,
    ..if f.totals.vat_in_euros != "" { ([TVA en euros], f.totals.vat_in_euros) },
    [Total TTC], f.totals.gross,
    ..f.totals.deductions.map(d => (d.label, d.amount)).flatten(),
    grid.cell(colspan: 2, line(length: 100%, stroke: 0.7pt)),
    strong(f.totals.due_label), strong(f.totals.due),
  ),
)

#v(0.9cm)

// Payment.
#if f.payment.len() > 0 [
  #label[Règlement] \
  #lines(f.payment)
]

#if f.notes.len() > 0 [
  #v(0.5cm)
  #label[Notes] \
  #lines(f.notes)
]

// Legal mentions.
#v(0.6cm)
#text(7.5pt, fill: muted, lines(f.mentions))
