# Public site of a broker: first release

**Status, 2026-12-28: built, for sale and for rent, W1 to W3, and open in production only for accounts chosen by hand. The first is the one of the product owner, with invented data; real customers wait for the lawyer. W4, search engines, is built only in part:** the titles, the canonical, the preview of a link and, in the API, what each page and the sitemap need. `robots.txt`, the `sitemap.xml` that a search engine reads and the structured data are not built, and every page has `noindex`. This version refuses `BROKER_SITES_INDEXED=true` outside development. Where the code or a later decision differs from the version of 2026-12-26, the text below is the corrected one, and "Decided while building" lists what changed. The nine questions of the first version are answered, at the end. What a lawyer or the council still has to read is marked **[confirmar]**: it holds putting the account of a real customer in the list, and does not hold writing it. `security-qa` reads each public part before it is turned on. Track: Full (migrations, isolation, public surface). Screens: `screens/my-site.md` and `screens/broker-site-*.md`. How the pages are arranged: `site-templates.md`.

Goal: a broker who already keeps properties in Imobflix turns on a site of their own, with the properties for sale and for rent that they choose, and who asks for contact there becomes a card in Novo.

The release is for **one broker alone, with only their own properties**: an individual account, no team, no property of another account.

Marks, as in `properties.md`: **[L]** decided by the product owner. **[B]** in the brief. **[R]** our recommendation. **[M]** left to the Maestro, reversible. **[Qn]** answered in question n, at the end. **[Dn]** follows doubt n, at the end, which the Maestro still answers. **[An]** depends on assumption n, below. **[confirmar]** legal or council reading, never decided here. **†** a text that waits for review. "P 69" is criterion 69 of `properties.md`.

## Words

| Here | On screen | What it is |
|---|---|---|
| Site | "Meu site" † | the public pages of one broker |
| Address | "Endereço do site" † | the part that names the site: `ana-exemplo` |
| Listing | "imóvel no site" † | the public copy of one property, with texts of its own |
| Purpose | "Comprar" / "Alugar" for the visitor, "venda" / "aluguel" for the broker | sale or rent. A property may have both, and each one opens and closes alone |
| Gate | not shown | the rule that decides, at each reading, whether a site or a listing may be seen |
| Visitor | not shown | who opens the site, without a login |

## What changes from earlier decisions

- **A21** ("Imobflix hosts no form page"). This site has a form hosted by us. The ready HTML for sites of others stays as it is. [L, to be recorded in `docs/delivery/decisions.md`]
- **The brief** publishes to a WordPress site of the broker. Both may live together; this release does not write to WordPress.
- **P 80** (public JPG copies of photos) stays for the portals. This site reads WebP in another way, criterion 38.
- **`access-shared.md`, "Search engines"** keeps every page out of them. The pages of a site become an exception, with a switch of their own (criterion 52).
- **`design-system.md`** has no brand of a broker in the app. The site is outside the app and takes one accent colour (criterion 26).

## Assumptions

A1 is decided. The product owner still has the others open: the text follows what is adopted for now, and each place that would change has the mark.

| | Adopted | With another answer |
|---|---|---|
| **A1** | **Decided: sale and rent.** Season rent stays out and is another spec | |
| **A2** | Goiânia and region, with addresses ready for other cities | Nothing in the address changes. The filter by city already exists from two cities on |
| **A3** | When a property is also in a shared portal, the main page for search engines is the one in the site of the broker | The canonical of criterion 54 points to the portal instead. One function decides it |
| **A4** | Who receives the visitor in their own site attends them | Only criteria 41 to 48 change. With properties of others, the lead needs a rule of its own |
| **A5** | The site does not depend on a plan | A check of the plan enters the gate of the site (criterion 12), and nothing else |
| **A6** | The broker chooses which properties appear | If every property had to appear, choosing leaves "Imóveis no site", and the review of the texts stays |

## Deliveries

| | Delivery | Useful alone because | Depends on |
|---|---|---|---|
| **W1** | "Meu site" with address, look, texts, properties and preview. Nothing is public | the broker prepares and sees everything | P1, P2 |
| **W2** | Public pages, for sale and for rent, still out of search engines | the broker sends the link | W1 |
| **W3** | Contact from the site into Novo, and the e-mail that tells it | the visitor becomes a customer | W2, C7 |
| **W4** | Search engines: index, sitemap, structured data | people find the site | W2, legal reading |

Each has its own review. W2 and W3 go on the air together: a site without a way to answer the broker is worse than none. [R]

## 1. Public pages

### Address

1. The site lives in a **path of the product**: `{WEB_URL}/corretor/{endereço}` [R].

| Page | Path |
|---|---|
| Home | `/corretor/{endereço}` |
| List | `/corretor/{endereço}/imoveis` |
| Property | `/corretor/{endereço}/imoveis/{título-e-código}`, as `apartamento-de-3-quartos-setor-bueno-im-0042` |
| About | `/corretor/{endereço}/sobre` |
| Contact | `/corretor/{endereço}/contato` |

`/imoveis` alone is a page of the app, so a site never takes a path of the root.

**Why a path and not `ana-exemplo.dominio`:** a subdomain for each broker needs a wildcard certificate and a DNS challenge in EasyPanel, which was not tested. The cost of the path: **the site has the same origin as the app.** So nothing typed by a broker is ever HTML, and no script of others enters these pages (criterion 34). Tracking codes of the broker wait for the domain of their own.

2. **The property is found by the code at the end.** The words before it are only for reading: when they are not the current ones, 301 to the current address.
3. **Address rule:** 3 to 40 characters, `a-z`, `0-9` and hyphen; starts and ends with a letter or a number; no two hyphens in a row; not only numbers. It is also valid as a label of a domain. The screen suggests the professional name.
4. **Reserved words** are refused: `www`, `api`, `app`, `admin`, `imobflix`, `suporte`, `ajuda`, `conta`, `entrar`, `imoveis`, `corretor`, `imobiliaria`, `construtora`, `lancamentos`, `servicos`, `anunciar`, `blog`, `mail`. The list is in one constant. Anything with `imobflix` in it is refused too, as `suporte-imobflix`.
5. **An address is never given to somebody else.** After a change, the old one answers 301 to the new one while the site is on. Up to 5 changes in 365 days. When the account is erased, only a keyed hash of each address stays, so that an old link never opens the site of another person. **[confirmar]** that the hash may stay.

### Pages

6. **Home,** in the order of the template in use: photo, name and CRECI of the broker, a short phrase, the search (from 4 properties on), the presentation, the areas, the highlighted properties (up to 6, or 3 in one template; without any chosen, the last ones published) and "Falar com {nome}".
7. **List:** 12 per page, the filters below in the address, and an order. **Sale and rent are never in the same list:** a price of 650 thousand and one of 2,500 a month cannot be ordered nor compared (P 24). One purpose is always chosen.

| Filter | In the address | Rule |
|---|---|---|
| "Comprar", "Alugar" | `finalidade` = `comprar`, `alugar` | both are links when the site has both. Without it in the address: "Comprar" when the site has something for sale, and "Alugar" otherwise. A property for sale and for rent is in both lists, each with its own price |
| "Tipo" | `tipo` | the categories that the site has |
| "Cidade" | `cidade` | shown only from two cities on **[A2]** |
| "Bairro" | `bairro` | the districts that the site has |
| "Preço de", "até" | `preco-de`, `preco-ate` | whole reais, of the purpose chosen: the sale price, or the rent of a month, without condominium fee or tax |
| "Quartos", "Vagas" | `quartos`, `vagas` | "1 ou mais" to "4 ou mais" |
| "Ordenar" | `ordem` | `recentes` (default), `menor-preco`, `maior-preco`, `maior-area`. The price is the one of the purpose chosen |
| page | `pagina` | above the last one, 404 |

The counts beside the options are of the purpose chosen. There is no free text search. A value that is not in the list is ignored, never an error. Areas in hectares and in m² are never compared: the order by area only appears with one "Tipo" chosen.

8. **Property:** the public photos, title, the sale price, the rent or both, the guarantees accepted and the day it is free when for rent, neighbourhood and city, features, description, code, CRECI, and the request for contact. No map: with only the neighbourhood, a pin would say more than what the owner allowed, or be wrong.
9. **About:** presentation, cities, neighbourhoods, specialties and languages, from the profile.
10. **Contact:** the form, and WhatsApp when the broker gave a number for the site.
11. **Every page has, in the frame:** the professional name, "Corretor(a) de imóveis" † and "CRECI-GO 00000", together and never cut, also at 320 px. Resolution COFECI 1.065/2007, articles 2 and 7, read on 2026-12-26, asks for the title and the number after the name of a person, in all advertising, with at least 25% of the size of the name; article 6 asks that a short name be registered in the council. A company adds the letter "J" after the number (article 5), so a CRECI of kind "Pessoa jurídica" shows "CRECI-GO 00000-J" and no "Corretor(a) de imóveis". **[confirmar]** the wording, the one of a "Secundária" registration, the size and whether "Nome profissional" may be used without that proof.

### Gate of the site

12. **A site answers only when all of this is true, checked at each reading and never copied:**
    - `BROKER_SITES_ENABLED` and `PROPERTIES_ENABLED` are on, and the account is in `BROKER_SITES_WORKSPACES`;
    - the check of the CRECI lets it, by the table of `creci-review.md`, criterion 33: nobody barred, and with `*` only who is checked;
    - the site is on;
    - the account is individual, not suspended, not closed;
    - the profile of its owner has "Nome profissional" and nothing in `missing_publishing_items`: so the CRECI is "Ativo" and is not of an intern;
    - the form of the site exists (criterion 41). It may be off.
13. **Otherwise the answer is the same 404** for a site that never existed, is off, or lost any of these. The page does not say which.

## 2. Which data of a property the site shows

14. **The public never reads the property.** It reads a **listing**: a separate row with an allowed list of columns (P 69). A new column of `properties.properties` stays out until somebody decides it, and a test fails while it is not in one of the two lists.
15. **Three kinds of data:**
    - **Copied:** follows the property, in the same transaction that changes it.
    - **Own text:** written or checked by the broker for the site, never the internal one.
    - **Checked:** used by the gate at each reading, never in an answer.

| # | Column of `properties.properties` | Public | How |
|---|---|---|---|
| 1 | `code_number` | yes | copied, "IM-0042" |
| 2 | `purpose` | only by what is open | checked, for each purpose (criterion 17) |
| 3 | `category` | yes | copied |
| 4 | `status` | only "Reservado" | checked **[Q3]** |
| 5 | `title` | no | the listing has its own. When it is the automatic one, the site makes it from the public fields |
| 6 | `title_is_manual` | no | |
| 7 | `description` | no | the listing has its own |
| 8 | `sale_price_cents` | with sale open | copied, and required for sale **[confirmar]** |
| 9 | `accepts_financing`, `accepts_exchange` | with sale open, when true | copied |
| 10 | `condominium_fee_cents` | yes | copied |
| 11 | `property_tax_cents`, `property_tax_period` | yes | copied |
| 12 | `rent_cents` | with rent open | copied, and required for rent **[confirmar]**. Of a month |
| 13 | `guarantees` | with rent open | copied. Shown as one of them, never as a sum: a contract takes only one (Law 8.245/91, article 37) **[confirmar]** |
| 14 | `available_from` | with rent open | copied. A day that passed is "Disponível já" |
| 15 | rental contracts, months, tenants and guarantors | **never** | |
| 16 | `private_area`, `total_area` | yes | copied, with the unit of the category |
| 17 | `bedrooms`, `suites`, `bathrooms`, `parking_spaces`, `rooms` | yes | copied |
| 18 | `floors` | yes | copied: how many floors it has |
| 19 | `floor` | no | with the neighbourhood and photos, helps to find the door |
| 20 | `built_in`, `furnished`, `private_bathroom` | yes | copied |
| 21 | `state`, `city`, `district` | yes | copied |
| 22 | `zip_code`, `street`, `street_number`, `complement`, `block`, `unit` | **never** | |
| 23 | `condominium_name` | no **[Q4]** | it is the address of a building |
| 24 | `reference_points` | no | free text that may give the street |
| 25 | `private_notes` | **never** | |
| 26 | `registry_number`, `registry_number_hash` | **never** | |
| 27 | `belongs_to`, `captor_member_id`, `registered_by_member_id`, `removed_by_member_id` | **never** | |
| 28 | `id`, `workspace_id`, `action_id`, `version`, `photos_version`, `search_text` | no | ids and counters stay inside |
| 29 | `created_at`, `updated_at` | no | the site shows when it was published there |
| 30 | `deleted_at`, `anonymized_at`, `leaving_since`, `transferred_at` | no | checked |

| Related data | Public |
|---|---|
| Owners, and everything about them | **never** |
| Documents and signed files | **never** |
| Authorizations: signers, to whom it was given, dates, exclusive, fee | **never**. Only the effect: the listing appears or not |
| Commission, fee, value for the captor | **never** |
| Price changes and history | **never**, not even "baixou de preço" |
| Photos chosen for the site | yes, the prepared versions, without metadata |
| Original of a photo, its name, its `sha256`, who sent it | **never** |
| Caption of a photo | the own text of the listing |
| Deals, visits, how many people asked | **never** |
| Developments and floor plans | not in this release: they need their registration number in the ad **[confirmar]** |

16. **Of the broker, public:** professional name, photo, CRECI (number, state), presentation, cities, neighbourhoods, specialties, languages: the public part of the profile, and nothing else. "Site", social networks, e-mail, address and phones of the profile are private and **stay so**: the screen of the profile promises it. The WhatsApp of the site is a field of the site, typed there.

### Gate of a listing

17. **Each purpose opens alone, and a listing appears while one of them is open.** Checked at each reading.

    **For the property:**
    - it is not removed, not anonymized, and not leaving or gone to another account;
    - its status is Disponível or Reservado **[Q3]**;
    - it has at least one public photo that is ready;
    - the broker checked its texts (criterion 20).

    **For each purpose, sale and rent:**
    - the purpose of the property includes it;
    - it has the price of that purpose: the sale price, or the rent;
    - it has a **written authorization in force for that purpose**, given for it alone or for both. Its situation is "Em vigor" or "Vence em breve", and the **signed file was sent** **[Q5]**. An authorization only registered, "Falta o arquivo assinado.", does not serve **[confirmar]**.

    So a property for sale and for rent whose authorization of rent ended goes on for sale, and nothing of the rent is left: price, guarantees, day, filter, count, structured data. The answer has `sale` and `rent`, each one an object or null, and null does not say why.
18. **The rule of the authorization is the one that already exists** (`Standing`, last day still in force, day of `America/Sao_Paulo`), written once in SQL, by purpose, and shared with the filter "Autorização" of the list. At 00:00 after the last day that purpose is out, without a job.
19. **What takes it off the site, and what happens after:**

| Happened | On the site | When it is solved |
|---|---|---|
| Vendido, Alugado, Fora do mercado | out at once, in both purposes **[D1]** | back at Disponível, it appears again |
| Authorization of one purpose ended, expired or replaced by one without the file | that purpose is out at once. The other goes on while its own is in force; without another, the page is out | with a valid one, it appears again |
| Lost the price of a purpose, or the purpose | that purpose is out at once, as above | filled again, it appears again |
| Lost the last photo | out at once | with one, it appears again |
| The broker takes it off | out at once | only by choosing it again; the texts stay |
| Property removed | out at once, and the listing is erased | restored, it does **not** come back alone |
| Only owner anonymized | out, and the listing is erased **in the same transaction** (ADR 0004) | never |
| One of several owners anonymized | goes on | the confirmation also lists the texts of the site, to be read by hand |
| Property left with a broker or arrived from an agency | the listing does not travel | chosen again in the new account |
| CRECI not active or barred by our team, profile incomplete, account suspended or closed, switch off | the whole site is out | the site comes back as it was |

"At once" is the next request: nothing of an HTML page is stored on the way (criterion 36). A page already open stays on the screen of the visitor.

20. **Texts of the listing.** On choosing a property, the broker reads what will appear: title, description and the caption of each photo. The description starts with the internal one, **to be checked**, and nothing goes out without "Conferi os textos e as fotos: não têm nome, telefone nem endereço do proprietário, nem o condomínio, o bloco ou a unidade do imóvel." † The mark stores who and when. **With the catalogue open for the account** (`catalogue.md`, criterion 14), the same sheet also asks where it appears: "No meu site", "No catálogo" or both. Taking it out of one does not take it out of the other.
    - Later changes of the internal text do **not** go to the site. The row says "O texto do imóvel mudou depois que você conferiu o do site." † with "Ver a diferença".
    - A photo added later stays out until chosen: "2 fotos novas não estão no site." † A photo removed leaves at once.
    - **Another neighbourhood, city or state takes the check back:** the property is out until somebody reads the texts and the photos again. "Localização" warns before saving, and the property then has the way to the check, or the names of who can do it.
    - A description with "R$" and a number has the warning that exists. With an amount in reais, the street, number, CEP, condominium, block or unit of that property, or something like a phone, e-mail or document, the server refuses the first time and says what was found. The mark is cleared, and the same texts are accepted when they are marked and sent again. It never blocks: the search may be wrong.
21. **Reserved** goes on with the mark "Reservado", and its button is "Quero saber se voltar". [R] **[Q3]**

## 3. "Meu site" in the panel

22. **Who:** `workspace:write`, in an individual account, with the switch on and the account in the list. Otherwise there is no item in the menu, no request, and the address answers as a page that does not exist. Reading and changing are audited, without the texts.
23. **First time, in steps** (`FormSteps`): "Endereço", "Aparência", "Contato", "Imóveis". Each one is saved. After them, the page has closed rows (`RecordRows`), as the property does. Screens: `screens/my-site.md`.
24. **Turning on** asks for: address, the form saved once, a way to talk (the form or a WhatsApp), a profile without missing items, and no mark left to fill, such as "[seu contato]", in the opening phrase, the text of the consent, the professional name or the presentation, also with the form off. The texts of a property never accept such a mark. What is missing shows as links to each place, and the button is not there. A site without properties may be turned on, and says so to the visitor.
25. **Turning off** takes everything out at the next request. Address, texts and choices stay. The site keeps why it is off (`off_reason`): the broker, or a return to a backup, which the panel says until the broker turns it on.
26. **Colours: the profile has none today.** The request supposed that they existed. The site stores **one accent**, chosen from nine that already passed the contrast table: "Preto" (default) and the eight label colours of `design-system.md`. Nobody types a colour. The site is always light in this release. [R]
27. **Photo:** the one of the profile. **Today it is stored as it was sent, with its metadata, the place included**: it never goes to the public like that. Choosing "Usar no site" † makes WebP copies of 160 and 480 px, without metadata, for the site. When the one of the profile changes, the screen offers to update it, and says that the old one may be seen for up to 1 hour.
28. **Texts:** "Frase de abertura" † (up to 120, of the site) and the presentation of the profile, edited there. In both: no HTML, no links made from text.
29. **Properties:** choose, check the texts, highlight up to 6, take off, and undo it while the texts are the ones that were checked. Up to 200 in a site [R]. Each row says, for each purpose, whether it is on the site or why not, with the way to solve it. The broker does not choose the purpose there: it follows the property.
30. **Preview** opens the real pages in another tab, `/meu-site/previa`, with the same components and the data of a **signed-in** route: it has what would be public if it were on, never more. A bar says "Prévia. Só você vê esta página." † The form there sends nothing. There is no secret link to a preview in this release.
31. Início gets one block, only with the site on: "Imóveis que saíram do site" † with the count, the first 5 and the first reason of each one, until it is solved or taken off.

## 4. Server

### Where things live

32. **A new crate `sites`, schema `sites`:** address, look, what the site is, and every route. It depends on no other module. Ports, connected in `app`:

| Port of `sites` | Implemented over | Answers |
|---|---|---|
| `BrokerDirectory` | `auth` | the public profile, what is missing in it, the bytes of the photo; nothing for an account that is suspended, closed or not individual |
| `SiteListings` | `properties` | for the public: a page of one purpose with its counts, one listing, similar ones, highlights, addresses for the sitemap, photo. Everything already past the gate of criterion 17 |
| `ListingDesk` | `properties` | for the panel: what is chosen, why something is out, texts to check, choosing, taking off, highlights |
| `SiteForm` | `customers` | the public text of the form, receiving a request, reading and saving it |
| `PortraitPreparer` | `properties` | WebP copies of the photo of the broker, by the preparer that the photos of a property already use |

The names in the code may differ. What counts is the line of each one.

`sites` has **every** route of this spec, of the public and of the panel. `properties` and `customers` get no new route: they export use cases, and `app` puts them behind the ports. So the whole contract is in one crate, and who writes one side does not wait for the other.

**The listings live in the schema `properties`,** not in `sites`. So the copy is written, refreshed and erased in the transaction of the property, without an event that may fail, and the gate is one query without crossing schemas. An event would leave a wrong price or the data of an anonymized owner on the air for as long as it waits (the reason of ADR 0004).

### Tables

```
sites.sites
  id UUID PK · workspace_id UUID UNIQUE · user_id UUID (whose profile)
  is_on BOOLEAN · off_reason TEXT NULL ('broker', 'restore'; always null while on)
  headline TEXT ≤120 · accent TEXT CHECK (nine values)
  look JSONB NULL · previous_look JSONB NULL (`site-templates.md`)
  whatsapp TEXT (E.164) · portrait_key UUID · portrait_source TEXT (key of the profile file it came from)
  portrait_sizes JSONB · address_changes TIMESTAMPTZ[] (the ones of the last 365 days)
  turned_on_at · version BIGINT · created_at · updated_at

sites.addresses
  address TEXT PK CHECK (criterion 3) · site_id · workspace_id
  is_current BOOLEAN · created_at
  UNIQUE (site_id) WHERE is_current

sites.retired_addresses
  address_hash BYTEA PK · retired_at

sites.templates (the ones that the broker makes, from M2 on)

properties.site_listings
  property_id UUID PK · workspace_id · code_number
  title TEXT ≤200 NULL (null: automatic) · description TEXT ≤5000
  highlight_position SMALLINT 1..6 NULL, unique in the account
  is_chosen BOOLEAN · is_checked BOOLEAN · checked_at · checked_by_member_id · seen_photo_ids UUID[]
  source_text_hash BYTEA
  category · sale_price_cents · accepts_financing · accepts_exchange
  condominium_fee_cents · property_tax_cents · property_tax_period
  private_area · total_area · bedrooms · suites · bathrooms · parking_spaces
  rooms · floors · built_in · furnished · private_bathroom · state · city · district
  rent_cents · guarantees TEXT[] · available_from DATE
  published_at · changed_at · version BIGINT
  FK (workspace_id, property_id) → properties.properties

properties.site_listing_photos
  public_key UUID PK (random, v4) · workspace_id · property_id · photo_id UNIQUE
  caption TEXT ≤120
  FK → properties.site_listings, → properties.photos ON DELETE CASCADE

customers.lead_forms
  + is_broker_site BOOLEAN NOT NULL DEFAULT false
  UNIQUE (workspace_id) WHERE is_broker_site

customers.site_lead_notices
  workspace_id UUID PK · waiting_since NULL · last_sent_at NULL
```

- `changed_at` moves only when something public changes. It is the `lastmod` of the sitemap.
- `source_text_hash` is of the internal description at the check: it only tells that it changed.
- The draft of the check has `source_hash`, of the description, the state, the city and the district of the property that were read. It is not stored: saving sends it back, and another one now is 409. `version` alone says nothing of a property that was never chosen, nor of the internal description.
- `seen_photo_ids` has the photos that the person could see at the check, chosen or not: any other one that is ready is new, also one that was still being prepared, or that was sent while the check was open. A property that only comes back, by "Desfazer", keeps the ones of before (`keeps_new_photos`).
- Three migrations, one for each module, all `20261230100000`. The one of `customers` begins with `SET LOCAL lock_timeout = '3s';`. **Only additions:** the previous version of the API goes on reading everything.
- **Refresh of the copy:** one function of `properties`, called by the only repository method that changes these columns, in its transaction. Statuses changed by a rental, a departure or an erasure need no refresh: the gate reads the property.
- Locks: the listing is always taken after its property, and nothing is locked after it. ADR 0004 gets one line.

### Routes

33. **Public, without a session.** They never read a cookie nor take an `Actor`: signed in or not, the answer is the same. Each has an output type of its own in `sites`, never one of another module, and a test compares the exact list of names of each JSON.

| Route | Answers |
|---|---|
| `GET /api/public/sites/{address}` | name, CRECI, headline, accent, portrait, presentation, areas, WhatsApp, form, purposes that the site has, highlights |
| `GET /api/public/sites/{address}/listings` | page, total and counts of one `purpose`, with the filters of criterion 7. It says which purpose it used |
| `GET /api/public/sites/{address}/listings/{code}` | one listing with `sale`, `rent` and its photos, and up to 3 more of the same district |
| `GET /api/public/sites/{address}/resolution?path=` | `found`, `moved` with the address, or `not_found`; and `is_indexed` |
| `GET /api/public/sites/{address}/sitemap` | addresses and `changed_at` |
| `GET /api/public/site-photos/{public_key}/{width}` | WebP |
| `GET /api/public/site-portraits/{portrait_key}/{width}` | WebP |
| `POST /api/public/sites/{address}/leads` | `received`, always the same (criterion 41) |

Panel, with `Actor` and `workspace:write`:

| Route | Does |
|---|---|
| `GET`/`PUT /api/site` | everything of "Meu site" but the properties; headline, accent and WhatsApp |
| `PUT /api/site/look`, `POST /api/site/look/undo`, `GET /api/site/templates` | the arrangement in use, going back once, the ready ones (`site-templates.md`) |
| `PUT /api/site/address`, `GET /api/site/address-availability?address=` | the address, and whether it is free |
| `PUT /api/site/state`, `PUT /api/site/portrait` | on and off; use the photo of the profile, or not |
| `GET`/`PUT /api/site/form` | the form of the site |
| `GET /api/site/preview`, `…/preview/listings`, `…/preview/listings/{code}` | the same output types of the public ones, in the look in use or, with `ready=`, in the one of a ready template |
| `GET /api/site/preview/photos/{public_key}/{width}`, `…/preview/portrait/{width}` | the same bytes, also with the site off |
| `GET /api/site/listings` | rows of "Imóveis no site", or the properties to choose from |
| `GET`/`PUT`/`DELETE /api/site/listings/{property_id}` | texts to check; choose or change; take off. `PUT` and `DELETE` answer the row |
| `PUT /api/site/highlights` | all the highlighted ones, in order. Answers 204 |

`PUT` and `DELETE` carry `version`, and an old one is 409. The order of the highlights does not: the last one wins, and only a property that is chosen may be there.

34. **Text is text.** Everything typed by a broker or a visitor is escaped by React. In the structured data, `<` goes as `\u003c`. The CSP of the app stays: no script, image, font or frame of another host. So no pixel, no map, no video from outside.
35. **How a page is served.** `imobflix-web` renders it on the server. `proxy.ts`, only for `/corretor/`, asks `resolution` first and answers **the real 301, 404 or 503 before the page starts**. It has to be there: with `cacheComponents` the page may already have sent 200 when it finds out that nothing exists ([Next.js, "Streaming"](https://nextjs.org/docs/app/guides/streaming), read on 2026-12-26). With the API down it is **503 with `Retry-After`, never 404**, or search engines would drop good pages.
    - New variable of `imobflix-web`: `API_INTERNAL_URL=http://imobflix-api:8080`. It has no `NEXT_PUBLIC_` and never reaches the browser.
    - The server sends no cookie of the visitor to these routes.
    - The root layout has `Providers`, with the watch of the session. It moves to the layouts of the four groups of today, so that a visitor makes no request to `/api/me`. The site is `app/(site)/corretor/[address]/`.
    - Without JavaScript the pages, the filters (a `GET` form) and the links work. Only sending the form needs it, as today.
36. **Caching.** HTML and JSON keep `Cache-Control: no-store`, as every answer today. Reason: a property that lost its authorization has to leave at once, and one broker does not need more. **Photos** are the only exception: `public, max-age=3600`, by a line of its own in the middleware `no_store`, tested by route. Limit, to be accepted: who already saw a photo may keep it for up to 1 hour, also after the logo of the account changes (`photo-logo.md`): the address stays the same and gives the new picture to whoever asks again. **When to change it:** when reading one page passes 300 ms in p95, cache the JSON for up to 30 seconds inside the API, never outside.
37. **Its own small pool:** 4 connections and 3 seconds for each query, apart from the ones of the app, as the dashboards have. A site under attack never stops the panel.

### Photos

38. The photo route receives only `public_key`. It finds the row, **passes the gate of the site and of the listing**, and streams the prepared version from the private storage. No path of the storage is accepted or shown, the original is never read, and the bucket stays private. Widths: the ones that the photo has; another is 404.
    - So there is **no second copy to erase**: a property that leaves takes its photos with it, and P 80 stays for the portals, which need files that last. [R, to be read by `security-qa`]
    - `public_key` is random, says nothing of the property, and is new when the photo is chosen again.
    - Memory: a photo or a portrait goes from the storage to the visitor in pieces, by `Storage::open`. **Measured with 40 visitors before an account enters the list:** criterion 66.
    - The API has up to 60 seconds to hand a photo over to the proxy. Then it closes that connection if the proxy is still not taking the rest, and the photo arrives cut.
    - Up to 60 photos on their way for each IP, and 400 in all. Beyond: 429 for the IP and 503 for all, with `Retry-After`. Each one counts until its connection with the proxy ends, and not only until the API finished writing.
    - **The time and the places are of the connection between the API and the proxy,** not of how long the visitor takes: what the proxy already took no longer counts here. They depend on one connection for each request, `keepalive off` in the Caddyfile.
    - **These places are of the photos only:** full, the pages of every site still open.
    - Cards ask for 320 or 640; the page, up to 1920. `srcset`, `sizes`, width and height always; `loading="lazy"` but in the first one, which has `fetchpriority="high"`.

### Limits of reading

39. In memory of the API, not in `auth.rate_limits`, which writes a row for each hit: **240 readings, 600 photos and 120 requests for contact a minute for each IP**, and 40 public requests at a time in all, but for the ones for contact, which may take long to arrive. A place is given back when the answer starts, so a photo on its way never holds one: criterion 38 has its own limit. A page reads at least twice, so 240 are fewer than 120 pages. Beyond: 429 with `Retry-After`. Limit: with two APIs, each counts its own.
40. **The address of the visitor in the pages** arrives through `imobflix-web`. `imobflix-web` has a fixed address in the network, `10.231.77.12`, which is in `TRUSTED_PROXIES`, and it only repeats the `X-Forwarded-For` that Caddy wrote. **Test:** a visitor who sends the header by hand is still counted by their own IP, and the limits of the sign-in did not change.

### Contact

41. **The form of the site is a lead form (C7).** One for each account, `is_broker_site`, whose only site is the origin of `WEB_URL`. It is edited in "Meu site" and does not appear in "Formulários do site", where turning it off or changing the address would break the site. Name in the history: "Site do corretor" †. Intent: buy, because C7 only knows buy and sell. **It has a route of its own,** `POST /api/public/sites/{address}/leads`: the account comes from the address, the gate of the site is checked, the key of the form never leaves the server, and the route of C7, which the sites of others use, does not change.
42. **Everything of C7 stays:** consent not ticked before, the proof of what was shown (`lead_form_consents`), the notice, the trap, `submission_id`, the order of the checks, the same 202, 5 per IP and hour, 200 per form and day, 3 per WhatsApp and day, 16 KB. The use case is the same one. It is a request of the same origin, so `auth::protection` does not change: a page of another site cannot send to it.
43. **Two optional fields, `property_code` and `property_purpose`** (`sale`, `rent`). `sites` finds the listing **of that account** by the code and gives it to the form, which writes `property_of_interest` itself: "IM-0042 · Apartamento de 3 quartos, Setor Bueno (para alugar)" †, or "(para comprar)" †. The body has no field for that text. Without the purpose, it is the one that is open; with both open, sale. A code that does not exist, or that left meanwhile, is not an error: the lead enters, as "IM-0042 (o anúncio já tinha mudado)" †, and in the deal that code is a link to the search of properties.
44. **New card:**
    - **Interest in buying:** linked to the property, with the title, use, type and value copied as in P 27, in the transaction that creates it.
    - **Interest in renting: the card enters Novo without the link,** and the interest says property and purpose. Today a deal only links a property that includes sale (P 31), and the funnel of rent, P4b, is not approved to build. A link would give the card the sale price of a property that the person wants to rent. When P4b exists, one rule changes, here **[D2]**.
    - **Person with an open deal:** joins it, as today, and the link and value of that deal do **not** change; the interest says which property it was.
    - Locks: customer, stage, deal, property, the order of ADR 0004.
45. The owner of the property is never added to the deal, and nothing about them goes to the visitor or to the answer.
46. **WhatsApp** is a link `https://wa.me/{número}` with "Olá! Vi o imóvel IM-0042 no seu site." †, and "…para alugar no seu site." † when only rent is open. It is not recorded as a lead, and the panel says so.
47. **Off:** with the form off the page has only WhatsApp. With neither, the site cannot be on. Saving it off puts the WhatsApp of the site in the place of "[seu contato]" in the text of the consent, which nobody reads then. Turning the form on again shows that text before saving.
48. **An e-mail tells the broker** **[Q6]**. It changes A12 only for this form:
    - to the e-mail of the login of the owner of the account, at most one every 15 minutes. The first request after a quiet time is told in the next round of the mailer, and the ones that come in the 15 minutes after an e-mail go together in the next one.
    - Subject and text: "Chegou um pedido de contato pelo seu site" † and "Abra Negócios para ver." †, with a link to `/negocios`. **No name, phone, message, property or count.** An e-mail is read on other screens.
    - Marked in the transaction that receives the lead (`site_lead_notices`), sent by a loop of `app`, as `owner_notice_mailer.rs`. A failure to send never loses the lead, and is tried again.
    - It is not sent when the trap was filled, for a repetition of the same `submission_id`, with the site or the switch off, nor to an account suspended or closed.
    - It goes on without a way to turn it off in this release: "Receber pedidos pelo formulário" is what stops them.
49. **Legal texts:** the suggested consent of C7, "Como o Imobflix trata os dados" and the policy of the broker, when given. **[confirmar]** the text, who is the controller, how long a request without an answer is kept, and whether a site without cookies of its own and without measuring needs any notice.

### Switches

50. In production the site starts on for the accounts of the list, and for nobody else. A value that is not valid stops the API, as the others:

| Variable | Effect |
|---|---|
| `BROKER_SITES_ENABLED` | `true` or `false`. On by itself in production. **`false` is the emergency stop of every site.** Off, and also on for who is not in the list: no menu, routes of the panel and public ones answer 404. What was stored is still refreshed, erased and restored |
| `BROKER_SITES_WORKSPACES` | the accounts that may have a site, separated by commas, by id. `*` only with the review of the CRECI on, and it is not everybody: `creci-review.md`, criterion 33. Empty: none. **The version brings the list, in `deploy/compose.prod.yml`,** and a value in the panel takes its place whole. Emptying it in the panel brings the one of the version back, so it stops nothing. **An account only enters after our team looked at the CRECI card and at the page of the council** **[Q2]**. The steps go to `docs/ops/` |
| `BROKER_SITES_INDEXED` | search engines (W4). In this version `true` stops the API outside development. Off: `noindex` in every page of every site. It stays off until the legal reading and the final Terms **[Q9]** |

`GET /api/me` gains `site_enabled`, true only when that account may use it.

51. **Tenancy.** The public routes take the account **from the address**, in one query, and every other query has `workspace_id`. `{code}` only makes sense with the address: IM-0042 of another account is another property. Photos are found by a random key whose row has the account. Test: accounts A and B, the same code in both, and each site shows only its own; a `public_key` of A in a page of B does not exist there.

### Backup, return and erasure

- **A return that cannot read the database of before** turns every site off with the reason "restore", since nobody knows which one was off or what was taken off it. The panel says it, and the broker turns it on after checking.
- **A return that reads it** leaves each site as it is now: one that is on stays on, because nothing of it was lost. A property whose neighbourhood, city or state came back different waits for the check.
- **An address is never free because of a return:** `docs/ops/` brings all of them back, and `reserve-site-addresses` holds the ones of accounts that were lost.
- **An account with a site is only erased after `erase-site`,** which leaves the hash of each address and nothing else.

## 5. Search engines (W4)

**Built: 53, 54 and 58. Not built: 56. Only the API is built of 52 and 55:** with `BROKER_SITES_INDEXED` on, `resolution` says `is_indexed`, and `GET /api/public/sites/{address}/sitemap` gives the addresses; off, that route answers 404. The web reads neither: `proxy.ts` puts `noindex` in every page of the product, these ones too, whatever the variable says, Caddy does the same in every answer of `/api`, the photos included, and there is no `sitemap.xml` nor `robots.txt`. Of 57, the 404 and its page are built, and what the panel and `docs/ops/` say of a removal is not.

52. **`X-Robots-Tag`:** `proxy.ts` leaves out `noindex` only when `resolution` said `is_indexed`: switch on, site on, page found and not a filtered one. Every other page of the product goes on as today. There is no `Disallow` in `robots.txt`: a page that they cannot read keeps an old result.
53. **Titles** (up to about 60 characters before the name) and descriptions, always from public fields:

| Page | `<title>` | Description |
|---|---|---|
| Home | "{nome}, corretor(a) de imóveis em {cidade}" † | headline, or "Imóveis à venda e para alugar em {cidades}. CRECI-GO 00000." †, only with the purposes that it has |
| List | "Imóveis à venda em {cidade} · {nome}" †, "Imóveis para alugar em {cidade} · {nome}" † | "{n} imóveis à venda com {nome}, CRECI-GO 00000." †, "… para alugar …" † |
| Property | "{título} · {nome}" † | "{área}, {quartos}, {vagas}. À venda por {preço}. Aluguel de {valor} por mês. Código IM-0042." †, only with what is open |
| About, Contact | "Sobre {nome}", "Falar com {nome}" † | first line of the presentation; the headline |

54. **Canonical:** each page points to itself, absolute, without the parameters that are not in criterion 7. **[A3]** The list has two main pages when the site has both purposes, `?finalidade=comprar` and `?finalidade=alugar`; the one without the parameter points to the one it shows. A property for sale and for rent has one page. Page 2 on points to itself. A list with another filter or another order has `noindex, follow` and no canonical. A canonical is a strong hint and not an order ([Google](https://developers.google.com/search/docs/crawling-indexing/consolidate-duplicate-urls)): the description of a portal has to be another one, or it may choose the portal.
55. **Sitemap:** `/corretor/{endereço}/sitemap.xml`, with home, the list of each purpose, about, contact and each listing that passes the gate now, with `lastmod` from `changed_at`. `/sitemap.xml` is the index of the sites that are indexed, and `/robots.txt` names it. Google ignores `priority` and `changefreq`, so they are not there ([Google](https://developers.google.com/search/docs/crawling-indexing/sitemaps/build-sitemap)).
56. **Structured data** (JSON-LD), only of what is visible in the page:

| Page | Types |
|---|---|
| Property | `RealEstateListing` with `datePosted`, `mainEntity` (`Apartment`, `House` or `Accommodation`; land and commercial, `Place`) with city and state and never a street, one `offers` for each open purpose: `price`, `BRL` and `businessFunction` `Sell`, or `LeaseOut` with the price of a month (`unitCode` `MON`); and `BreadcrumbList` |
| Home, About | `RealEstateAgent` with name, photo, `areaServed` and the CRECI as `identifier` |

[`RealEstateListing`](https://schema.org/RealEstateListing) is of schema.org. We found no rich result of Google for it, so nothing is promised to the broker. No review nor rating.

57. **A page that left:** 404 and out of the sitemap at the next request. The page says that it is not in this site and shows others. The same answer for one that never existed. A result may go on in the search engine for some days: the panel says so, and has the link of the removal tool of Google, which only the owner of the domain, us, can use. `docs/ops/` gets the steps, for an order or a request of an owner.
58. **Preview of a link** in a chat: title, description and first public photo of that page. The other pages of the product keep the same preview for all. WhatsApp with WebP was not tested.

## 6. What must not block a domain of their own

Nothing of it is built now. The code of this release respects these rules:

- **One function finds the site,** from host and path. Today it only knows the path. Pages receive the site, never the address in the URL.
- **One function writes every link,** from a base: `/corretor/ana-exemplo` today, nothing in a domain of their own. No link is written by hand.
- Canonical, sitemap, structured data and preview use the same base, absolute.
- `lead_forms.sites` already has a list of origins: the new domain is one more.
- No page needs a cookie, and the ones of the app have `__Host-`, so they never go to another host.
- Old addresses go on answering 301 to the new domain.
- What is left for that release: proof of the domain, certificate on demand in Caddy or EasyPanel, HSTS of each host, `Host` that is not known answering 404, the line in `auth::protection`, removal when the domain expires, and scripts of the broker.

## 7. Acceptance criteria

Beside the rules above, which are criteria too:

59. **Journey:** a broker with a complete profile chooses an address and a colour, picks three properties, one for sale, one for rent and one for both, checks the texts, opens the preview, turns the site on and sends the link. A visitor without a login filters by neighbourhood in "Comprar", opens a property and asks for contact: the card is at the top of Novo, linked to the property, with the consent stored. Another one does it in "Alugar": the card is there, without the link, and says that it is to rent. The broker gets one e-mail, without data of either.
60. **No private data:** with every column of the property, owner, authorization and document filled with a marked text, no public answer, HTML, structured data, sitemap, header, log or error has any of the marks. The test goes over **every** public route by itself.
61. **Each row of criterion 19** has a test that changes the state by the real route and reads the page, the list, the count, the filters, the sitemap and the photo in the next request.
62. The last day of the authorization still shows the page at 23:59 and not at 00:00 of Goiânia, with the clock of the server in UTC.
63. Site that never existed, off, suspended, closed, out of the list and with the CRECI suspended: same status, same body, same headers.
64. Visitor, signed-in owner and somebody signed in to another account get the same bytes.
65. Changing the price or the rent in the panel shows the new one in the next request of the site.
66. 40 visitors at once, opening pages and photos for two minutes, while 180 connections from three other addresses take a photo and hardly read it: every page opens, no container stops, the API stays under 80% of its memory limit, and the panel answers in p95 in up to 150 ms, or twice what it took alone when that is more. Measured on the production images and limits by `.github/workflows/site-visitors.yml`.
    - A broker out of the list, with the switch on, has no "Meu site" in the menu, no page at `/meu-site`, and 404 in every route of the panel and of the site.
67. Largest image of a property in up to 2.5 s in a simulated 4G phone, in the production build.
68. **Sale and rent:** for a property for both, with one authorization of each, ending one leaves the page with the other, and no public answer, HTML, count, filter, order or structured data has the price of the one that ended. The same with one authorization for both, ended: the page is out. No list has the two purposes. One only for rent never shows "Aceita financiamento".
69. axe without failures in each page and each colour; keyboard only; 320 px with text at 200%; 360, 768, 1024 and 1280 px.

## 8. Tests

| Level | What |
|---|---|
| Unit | address rule and reserved words; slug of the property; automatic title; gate of the site; search of phone, CPF and street in a text; base of the links |
| Database | gate against each state, for each purpose, alone and with the other; refresh of the copy in each write of a property; no refresh when nothing public changed; erasure; highlights; isolation of two accounts |
| HTTP | exact names of each JSON; 404 identical; limits; `no-store` in all but photos; cookie ignored; routes in `WITHOUT_SIGNING_IN` |
| `app` | every column of `properties` in one of the two lists; every table in the erasure, the closing of the account, the restore and the grants; switches |
| Playwright | screens of the panel and of the site, with and without JavaScript, status 301, 404 and 503, titles, canonical, structured data |
| e2e-stack | the journey of 59 with the real API, Caddy and storage; IP through the two proxies |
| Security review | public surface before W2; the form before W3; indexing before W4 |

## 9. How to split the work

First, **one person writes the contract**, in one small change: the routes of criterion 33 with their types, and the ports of 32. Nothing answers yet. After it, **A, B, C, D, E and F run at the same time**, and no file is in two parts.

| | Part | Files, only of this part | Waits for |
|---|---|---|---|
| **0** | Contract and ground | `backend/crates/sites/**` (types, ports, routes that answer 404), `backend/Cargo.toml`, `backend/Cargo.lock`, `backend/Dockerfile`; one line in `backend/app/Cargo.toml` and one in `backend/app/src/http.rs`, for the contract to be in the generated file; `frontend/openapi.json` and `frontend/lib/api/schema.d.ts`, generated | nothing |
| **A** | Site in the server | `backend/crates/sites/**` but `application/ports`, its migration | 0 |
| **B** | Listings, gate by purpose and photos | `backend/crates/properties/**`, without routes | 0 |
| **C** | Form of the site, link with the property and the mark of the e-mail | `backend/crates/customers/**`, without routes | 0 |
| **D** | Public profile, bytes of the portrait and `site_enabled` in `GET /me` | `backend/crates/auth/**` | 0 |
| **E** | Ground of the frontend | `frontend/app/layout.tsx`, the layouts of the groups of today, `frontend/proxy.ts`, `lib/broker-site/base.ts` | 0 |
| **F** | Public pages | `frontend/app/(site)/**`, `frontend/features/broker-site/**`, `frontend/e2e/broker-site.spec.ts` | 0; E for the real address |
| **G** | Wiring | `backend/app/src/**`: `http.rs`, `config.rs`, `sites.rs` and `site_lead_mailer.rs` (new), `terms_routes.rs`, `grants.sql`, `main.rs`, limits, `no_store`, and `app/src/tests/**` | A to D |
| **H** | "Meu site" | `frontend/app/(app)/meu-site/**`, `frontend/features/my-site/**`, `components/shared/nav-items.ts`, the block of Início in `frontend/app/(app)/page.tsx`, `frontend/e2e/my-site.spec.ts` | 0 for the screens; D for the item of the menu; F for the preview |
| **I** | Operation | `deploy/compose.prod.yml`, `docs/ops/**` (`erase-account.sql`, `restore-keep.sql`, `deploy.md`, `next-deploy.md`, `site-watch.md`, the check of the CRECI), `.github/scripts/**` | A to D for the tables |
| **J** | Whole journey | `frontend/e2e-stack/broker-site.spec.ts` | all |

- **`frontend/openapi.json` and `schema.d.ts` are always generated, never written by hand.** After 0, only D changes them (`site_enabled`). A part that needs another type or port says so and stops: it changes 0, not its own copy.
- Until G, the routes are in the contract and do not exist: 404. The screens are written against the types and a fake server.
- The preparer of images is in `properties`. For the portrait, B exports one function and G connects it to `PortraitPreparer`: D only gives the bytes.
- W4 is a part for later: `sitemap.ts`, `robots.ts`, structured data, and one line in `proxy.ts`.
- Order of joining: 0, then A to F in any order, G, H, I, J. Everything goes in turned off.

**Documents to update with the code:** `CLAUDE.md`, if a rule changes; `decisions.md` (A21, A12 for the form of the site, and the answers below); `backlog.md`; `properties.md` (P 69 and P 80 cite this file); ADR 0004 (one line of the lock); `customers-base.md` (C7); `screens/access-shared.md` (search engines, preview of links); `design-system.md` (accent of the site); `screens/broker-profile.md` (the photo in the site).

## Decided while building

Each one is already in the text above or in the screens. Reversible, and waiting for the product owner where a text has †.

| Subject | Before | Now, and why |
|---|---|---|
| Marks such as "[seu contato]" | only in the consent | they hold turning on in every text of the site, also with the form off: nobody would see them before the public |
| Words found in a text | one sentence for each kind | one sentence of the server with every piece found, so that the broker sees where |
| Neighbourhood or city changed | not said | the property leaves until it is checked: the texts may speak of the other place |
| Lead of a property that left | "(fora do site)" | "(o anúncio já tinha mudado)": it may be there, with another purpose |
| Limit of readings | 120 a minute | 240: each page reads twice or more |
| Places for photos | 20 of their own | the same 40 of every reading, until the answer starts, and then the ones of criterion 38 |
| "Desfazer" | always | only with the texts that were checked, and unchanged. It gives the highlight back and keeps the notice of new photos |
| Site off after a return | not said | `off_reason`, told in the panel |
| Photo already seen | accepted in silence | said in each place where a photo leaves |
| Home and look | one arrangement, Geist | four templates, and Federo in the titles and amounts of the site |

## Known limits

- "Desfazer" uses two requests, one for the property and one for the highlights. When the second fails, or 6 others are there, the notice asks to look at the highlights.
- The order of the highlights reads every property chosen, 100 at a time. When that fails, the screen says so and offers to try again.
- "Ligar imóvel", in a deal, searches the whole text of the interest: with "(o anúncio já tinha mudado)" it may find nothing. The link of the code may open an empty list, when the property was removed.
- The consent keeps the WhatsApp that was put in it. Changing the number later does not change it.
- "Conferir textos e fotos" does not repeat the text of the site beside the one of the property: it is in the field above.
- The search for the condominium, the block and the unit looks for what is in the fields of the property. It does not find a name written in another way, a unit that is only a letter, nor what is only in the complement: whoever reads the text takes it out.
- A profile photo changed on another device while "Aparência" is open is only told after the page reads the profile again.
- Whoever leaves the first time at step 4 comes back to the page, not to the step.
- With text at 200%, the longest problem of the address may take a third line and push what is below.

## For the legal review [confirmar]

A lawyer, and the council of Goiás where it says so. None of these is decided here. **Each one holds turning the site on for real customers; none holds writing it turned off.**

1. How name, title and CRECI appear, and the short name (criterion 11). Council.
2. Whether an authorization registered, with the signed file, is enough to announce on the internet, or it has to name the channel; and whether one for sale or for rent serves only its purpose, as the site does. Decree 81.871/78 and Law 6.530/78, already cited in `properties.md`. Council.
3. Whether a property may be announced without a price, what the condominium fee and the tax need beside it, and how the total of a rent and the guarantees accepted are shown (Law 8.245/91, article 37). When a property that is rented is also for sale, the preference of the tenant (articles 27 to 34).
4. Text of the consent, controller and operator, and how long a request is kept.
5. The keyed hash of an address after the account is erased.
6. Whether Imobflix answers for what a broker publishes, and the way to receive a complaint. The footer has "Avisar sobre um problema" †, to the support address.
7. Terms and Privacy: today they do not describe a public site. They hold search engines too.

## Out of scope

Domain of their own; properties of other accounts and the shared portal; agencies and teams; developments; season rent; the funnel of rent (P4b); blog; reviews; map; video; tracking and numbers of visits; the visitor who wants to sell; login of the visitor; visits scheduled online; other languages; dark theme; portals and WordPress.

## Questions, answered

On 2026-12-26 the product owner let the Maestro go on with the recommendations.

| | Question | Answer |
|---|---|---|
| **Q1** | Where does the site live? | `/corretor/{nome}`. The domain of their own comes later (section 6) |
| **Q2** | Who checks the CRECI before a site goes on the air? | our team, by hand, before the account enters the list |
| **Q3** | Does a reserved property stay? | yes, with "Reservado" and without asking for a visit |
| **Q4** | May the name of the condominium appear? | no, for now |
| **Q5** | Does an authorization without the signed file serve? | no: only with the file |
| **Q6** | An e-mail when somebody asks for contact? | yes, without data of the customer |
| **Q7** | Which WhatsApp appears? | one typed for the site, never the one of the login |
| **Q8** | Which colours? | nine ready ones |
| **Q9** | When may Google show the site? | after the legal reading and the final Terms |

## Doubts for the Maestro

The code follows both recommendations. Each one is still open to another answer.

1. **D1: a property for sale and for rent that becomes Alugado leaves the site also for sale?** *Recommendation:* yes, as written. The status says that it is not free, and selling a rented property has the preference of the tenant to be read by a lawyer. The other way costs one line in the gate.
2. **D2: a request to rent enters the funnel of today, without the link with the property?** *Recommendation:* yes, until P4b. The other way is to hold rent on the site until P4b exists.
