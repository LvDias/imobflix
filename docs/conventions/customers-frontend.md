# Customers frontend, shared pieces

`frontend/features/customers/shared`, built by W0b on mocks and used by W1–W7. Behavior: `product/screens/phase-2-shared.md`. All of them can be seen in `/componentes/clientes` (test build).

The pieces that properties use too live in `components/shared` and `lib/api` (`answer.ts`, `pages.ts`); the old paths in `features/customers` only export them again.

## Data comes in by props

The routes of C1–C5 were not in the OpenAPI yet, so the pieces take functions and queries, and the prop types are only what a piece shows. The area writes the call with `api` in its own `api/` folder and maps the answer. Throw `ApiError` when it is refused: the pieces read `status`, `detail` and `retryAfter`. Return the promise of `invalidateQueries` from a write, so that focus moves after the list is updated.

| Piece | The area gives |
|---|---|
| `ContactSearch` | `search(query, signal)`. `query` is `{ text }` or, for a whole CPF or CNPJ, `{ document }`. A mobile number typed with digits only can also be a valid CPF (62999989970) and comes as `{ documentOrWhatsapp }`. Both go in the body of a POST, never in an address (A26). Without `customer:document` the piece never asks for `{ document }`, but still asks for `{ documentOrWhatsapp }`: the API must then look only at the WhatsApp (to agree with C1). Without `onCreate` there is no "Cadastrar novo cliente". `participantIds` shows "Já participa", or `participantText`; leave the current customer out inside `search` |
| `usePossibleMatches`, `PossibleMatches` | `find(person)`. See below |
| `LabelPicker`, `LabelBadge` | the query of labels. `labelColors` has the class and the pt-BR name of the 8 colors |
| `MemberPicker` | nothing: reads `GET /api/members`. `several` for a list. Ids are **member** ids, never the user id of `/api/me`; `useCurrentMember` gives the reader's |
| `Timeline` | `entries` (all pages in one list), the infinite query, `headingRef`, `onSave`, `onRemove`. `place="contact"` links the deal of each entry |
| `ActivitySheet` | `onSave`. "Registrar contato", and editing with `saved` |
| `FollowUpProvider` | `source` with every call (`reload` returns the promise of the refetch, and the sheet closes after it), and `fixed` when the page is of a customer or a deal |
| `useFollowUpSource` | nothing: the `source` of `FollowUpProvider` over the API of C1–C3, the same for the record, the card and the agenda. After a write it waits only for the lists whose key starts with `followUpsKey`, and refreshes the rest of `["customers"]` in the background |
| `contactKey`, `readContact`, `revealField` (`shared/api/contact-record.ts`) | nothing: the record of a customer, and the audited reading of the CPF, the CNPJ or the RG |
| `readTemplate`, `fieldGroups` (`shared/schemas/template-fields.ts`) | the fields of the contract templates. A new one goes there and in `deal/components/fill-template.ts`. The text is read once: what fills a field is never read again |
| `PrintCopy` (`deal/components`) | what goes to paper in place of the page, while it is mounted. The rule is in `app/globals.css` |
| `useStages`, `useLabels`, `searchContacts`, `findMatches` (`shared/api`) | nothing: the calls of C1, C2 and C5 |
| `FollowUpItem`, `NewFollowUpButton` | used under the provider. `handOver` adds "Passar para…", only for the list "Sem responsável" |
| `DocumentUpload` | `upload({ file, kind }, { onProgress, signal })`: use `sendWithProgress(onProgress)` and pass `signal`. Reload the list when it settles, also after a cancel: the file may have arrived. "De quem é?" goes in `children` |
| `TaxDocumentField`, `RgField`, `RgIssuerField`, `AddressFields` | a `FormProvider` with the names of `schemas/identity.ts` |
| `LoadMore`, `ResultMessage`, `listClass` | moved here from the agenda. The infinite query; the text that a screen reader hears after a search |
| `NewItemForm`, `EditItemForm` | a list edited in place, one text per row: `schema` with the field `text`, `onFailure` for what does not belong to the field |
| `ItemOptions`, `ItemAction` | the buttons of a row: icons from `md` on, behind "Opções de …" on the phone. The row keeps `open`, so that the focus finds the button again |
| `useSheet` | opens a sheet and returns the focus to the button, or to the heading when the button is gone |
| `RecordSection`, `SectionJump` | a card of a record with its `h2`, and "Ir para" below `lg` |
| `SaveFailure` | `error`, and `onReload` to offer "Recarregar" when someone else saved first (409) |
| `LabelBadges`, `parseAsOption`, `sourceLabels` | labels of a record; a filter kept in the address in pt-BR; names of the sources |
| `useLabels`, `searchContacts`, `findMatches` (`shared/api`) | every label of the account; search for `ContactSearch`; `find` for `usePossibleMatches` |
| `pages`, `joinPages`, `useStageNames` (`shared/api`) | "Carregar mais" queries; name of each stage by id |
| `FollowUpsBlock`, `FileList` (without `onRemove` it only opens), `useFiles`, `RecordBlock`, `Values` | blocks of a record, for a contact or a deal: `place` is `{ contact_id }` or `{ deal_id }`; `uploadTo` says who the file is of |
| `ValueAndFee`, `schemas/fee.ts` | the value and the two linked fee fields, with the names of `FeeValues`. `toFeeBody` sends only the one that was typed. In the card the fee is optional; requiring it to close belongs to the schema of W4 |

## Rules

- **Search of customers:** the text of `GET /contacts` goes in an address, and addresses go to logs. Before searching, call `searchRefusal(text, canSeeDocuments)` of `components/private-search.ts`: when it returns a notice, show it and ask nothing. `staysOutOfAddress(text)` says whether the text may be in the URL of the page. A CPF or a CNPJ, also with letters, is known by its check digits, alone or in a sentence. Without them, what looks like one being typed or typed wrong stays out by its marks and its number of digits, except an amount with thousands ("350.000") and a word with a number ("Residencial12"). `toContactQuery` picks the route.
- **Possible matches:** on submit, `if (await isNew(person)) save()`, inside the `try` that shows the form alert. Call `clear()` when name, WhatsApp or e-mail changes. "Cadastrar mesmo assim" saves without checking.
- **Documents:** `null` in `document` or `rg` means "keep": leave the field out of the request. `""` erases. Start with `null` when there is a saved value and `""` when there is none. `recordId` is the contact id. A company has no RG. In the record of W1, where the whole address is optional, put above `AddressFields`: "Preencha só o que você tiver. Nada aqui é obrigatório.". Requiring the fields to close a deal belongs to the schema of W4; `AddressFields` takes `fields` to show only what is missing, and `TaxDocumentField` takes `error` for "já está em outro cadastro" with its link.
- **Follow-ups:** put one `FollowUpProvider` per page, above every list, never inside a block that disappears when it is empty. `headingRef` must be a heading that stays when the list empties. `NewVisitButton` shows nothing with visits off. The search of properties comes from the page, as `PropertySearch`; without it, a visit takes only a typed place.
- **Dates:** `components/dates.ts` has "Hoje", "Amanhã", late, passed today and the conversion to an instant, in `America/Sao_Paulo`.

## Contacts (W1)

`features/customers/contacts`: `/clientes` and `/clientes/{id}`.

- **Sections of the record:** `EditableSection` with a `SectionForm`. Each one sends only its own fields and the version read when the sheet opened.
- **Labels:** two requests. When editing, the labels go first, because they move no version. When creating, the contact goes first; if the labels fail, the person goes to the record with a warning and the contact is never sent again.
- **Consents (C7):** go below "Base legal" in `ProfileSection`. Show `page_url` as text, never as a link.
- **Privacy actions:** see "Privacy (W7)" below.
- **New deal (W2):** the record links to `/negocios?novo=1&cliente={id}`.

## Board (W2)

`features/customers/board`: `/negocios`, board and list.

- **Moving a card:** `shared/api/place-deal.ts` sends it, `passage(from, to, canClose)` in `shared/components/stage-rules.ts` says what each stage accepts, and `MoveSheet` is "Mover para". The open card (W3) uses the same three. After any change to a deal, refresh with `useRefreshDeals` or invalidate `["customers", "board"]` and `["customers", "deals"]`.
- **Closing, losing, reopening:** `app/` passes `EndingSheet` (see "Closing (W4)") to `DealsPage`. The card has not moved when it opens; `onClose` returns the focus.
- **Close date and loss reason:** `Outcome`, in `deal-details.tsx`, takes the place of the next action in a card or row of an ended stage.
- **"Pode ser repetido" (C7)** goes in `Highlights`, neutral and without the border of `highlightBorder`. Text of a visitor is never a link.
- **New deal from another page:** `/negocios?novo=1&cliente={contact id}`.
- **A page at full width** puts `data-full-width` on its root element.
- **The board refreshes by itself** only while nothing is held, open or being saved. Never write to its cache outside `useBoardCache`: a refresh already on its way would undo the change, so `pause()` comes first.

## Open card (W3)

`features/customers/deal`: `/negocios/{id}`.

- **Sections:** `DealSheet` with a `DealForm`. Each one sends only its own fields and the version read when the sheet opened. A 409 `refused` closes the sheet, reloads the deal and shows why.
- **"Propostas":** `ProposalsSection`, only with `proposals_enabled`. It is the only place that changes a proposal with a state: the timeline shows it without buttons. One without a state goes on in the timeline as before. The words of both are in `proposal-text.ts`. On Início, `OpenProposalsBlock` lists the open ones, only with `proposals_on_home_enabled`, and changes none.
- **Focus:** `useSheet(headingRef)`, of `shared`, returns it to the button that opened the sheet, or to the heading when the button is gone. `landOn` sends it somewhere else.
- **Writes with no form** (move, remove a person, remove the deal) report failures with `useFailureReport`.
- **Closing, losing, reopening:** `app/` passes the same `EndingSheet` to `DealPage`; here `deal` is the whole `DealDto`.
- **"Pode ser repetido"** is `DuplicateNotice`, above `SectionJump`, in `OpenDeal`. Text of a visitor is never a link.
- **Links to a field of a customer:** `/clientes/{id}#documentos` and `#endereco`; the record focuses the section of the address.

## Closing (W4)

`features/customers/closing`: one `EndingSheet` for the board, the list and the open card.

- **Version:** the sheet reads the deal again when it opens and closes with the version of that reading. Only its own change of participants moves it on, so a change by someone else always ends in 409 and "Recarregar".
- **What is missing** is the `missing` of the deal in the cache. A save of a person reads the deal again; a 422 `closing_incomplete` writes its list there.
- **Forms side by side:** each buyer has a `<form>` beside the main one, and `FormSheetFooter` takes `form` (the id of the main one) because it stands outside it. `onTyping` tells the footer that a buyer has something typed.
- **Fee of the authorization:** `AuthorizationFee`, only with `authorization_fee_hint_enabled`, reads the authorizations of the linked property, as who sees documents already does, and offers the agreed fee of the one in force for sale. It fills nothing by itself, and a failed reading shows nothing.
- **Refusals:** `useEnding` closes the sheet on 403, 404 and 409 `refused`, with the reason in a toast; anything else stays in the sheet.

## Settings (W6)

`features/customers/settings`: `/configuracoes/funil` and `/configuracoes/formularios`.

- **Moving a stage** changes the list at once and sends the whole order. Quick clicks go one after the other, and a refusal puts the list back.
- **Ready HTML:** `leadFormHtml(form, origin)` in `components/lead-form-html.ts`. No blank lines and no `&&`, or some WordPress editors break it. Every value that comes from a person is escaped there.
- **Consents (C7):** the code carries the version of the text, so a changed text only counts once the new code is pasted.

## Properties (P1b)

- **`features/customers/properties`:** `OwnersSection` and `RegistryNumberSection` take `property` (`id` and `version`). They use the search of customers, so they live here and `app/` passes them to the page of the property, which leaves them out of an anonymized one. Each one draws nothing without its permission (`customer:read`, `customer:document`).
- **Version:** each section reads again when the `version` it receives changes, and after saving it invalidates `["properties"]`, so the page reads the property again.
- **"Imóveis" in the record of the customer:** `PropertiesBlock`. `usePropertyAccess` says whether to ask for anything: nothing in an agency, nor with `PROPERTIES_ENABLED` off.

## A registered property in a deal (P1c)

Behavior: `product/screens/properties.md`, sections 3 and 5. Nothing of it is drawn, nor asked for, when `usePropertyAccess` says no.

- **Preview of a file:** `FilePreview` draws one just chosen, and `SavedFilePreview` one of a `FileList` that has `previewOf`. Both draw one at a time, in the same line. A PDF is read in one worker and drawn in another, never in the page, so the page stays free and time ends both; a browser without `OffscreenCanvas` keeps the icon. The memory limits are in `pdf-limits.ts`, which runs in each worker before the library and changes nothing inside it. An update of `pdfjs-dist` has to pass `e2e/file-preview.spec.ts`, which draws a page just below each limit and sees the worker end above it. **They were measured only in Chromium on a computer, never on an iPhone.**
- **Properties gives two pieces to the open card:** `app/` passes `property` (`PropertySlots`, in `shared/components/property-slots.ts`) to `DealPage`: the search and the title of today with its link. `deal/components/property-link.tsx` links, changes and takes away. A development comes the same way, in `development` (`DevelopmentSlots`): the search and the choice of the floor plan, used by `development-link.tsx`. A deal has one or the other, so only one of the two blocks shows. `what-changes.tsx` is the preview of both.
- **The link and the owners who were ticked go in one `PATCH`** (`property_id` and `parties`): either both are saved or none, so there is no notice of half a save.
- **Owners:** `OwnerChoice` (`shared/components`) for the sheets and for the closing. They never enter ticked.
- **The closing** warns with `OwnerNotice`, which never stops it.
- **The page of the property gets `PropertyDeals`, `CreateDeal` and `DealCounts`** (`board/components/property-deals.tsx`). The three share one query, under `["customers", "deals"]`, that reads every deal of the property, since the page counts them.
- **`NewDealForm` with `property`** has no field for the title, and sends `property_id`. An empty value takes the price of the property.

## Privacy (W7)

`features/customers/privacy`: "Unir cadastros", "Exportar dados" and "Anonimizar". Behavior: `product/screens/phase-2-privacy.md`; the API and its limits: `customers-privacy.md`.

- **Entry points:** `app/` passes `PrivacyActions` to `ContactPage` and `MergeSheet` to `DealPage` (types in `shared/components/privacy-slots.ts`). "Unir cadastros" also starts from a CPF or CNPJ of another record (`DocumentsForm`) and from "Pode ser repetido" of the open card (`DuplicateNotice`). All need `useCanManagePrivacy`.
- **After a merge or an erasure the page is replaced** (`replaceDocument`), never routed: Next keeps hidden pages alive, with the old data in them. `announceErasure({ id, reason })` tells the other tabs of the browser. All drop the cache at once and open their next page as a new document (`ErasureWatch`), so no hidden page comes back. After an erasure, a tab that shows the person also reloads. After a merge, only the page of the discarded record reloads: the others refresh and keep what is being typed. Only the id and the reason go through the channel. `useFinalWrite` does all of it, keeps the sheet open while the request runs, and pulls nobody back who already left the page.
- **A new query with data of a customer** must have its key under `["customers"]`, or `mustReload` and `dropPersonalData` will not find it. `dropPersonalData` also drops `["properties"]`, which has the address of who was erased, and `["finance", "commissions"]`, which has the `buyer_name`; the key is written there by hand, because customers does not import finance. Another query of finance with a name must be added there.
- **What a merge keeps** is computed in `merge-rows.tsx` with the rules of `filled_from` in `backend/crates/customers/src/enterprise/entities/contact.rs`. Change both together. The screen only has masked CPF, CNPJ and RG, so `merge-comparison` says which ones differ.
- **The export** never goes through a query or a mutation, so the content stays in no cache. Closing the sheet cancels it.

## Reminders of the agenda

`features/customers/agenda/components/reminders-watch.tsx`, once in the `(app)` layout. Behavior: `product/reminders.md`.

- It looks at the clock every 15 seconds, and never waits with one long `setTimeout`: that one stops while the computer sleeps.
- `claimReminder` is what keeps one sound for all the tabs and no notice again after a reload: `localStorage` inside a lock. The keys are ids, dates and hours, never a name, and leave after a day.
- `canSound` is asked before a claim: a tab that the browser keeps silent leaves the sound to another one.
- The reading is of its own key under `followUpsKey`, so completing or moving in the same tab reads it again.
- With the site closed: `push-reminders.tsx`, with `PushWatch` in the `(app)` layout, and `public/sw.js`, which has no `fetch` on purpose. A worker that answered requests would keep pages of an account in the browser.

## To confirm when the routes exist

The values of `documentKindLabels` (C4), `reasons` of a match (C1), and the field names of a 422 of follow-ups and activities (C3): `action`, `due_on`, `due_time`, `assignee_id`, `contact_id`, `deal_id`, and `property_id`, `note` and `visit_outcome` of a visit; `kind`, `occurred_at`, `amount_cents`, `text`, and `valid_until` of a proposal.
- **The month of a rental (P4c1)** is in `properties/`: `schemas/month.ts` has the only types of its screens, with names of the screen and not of the API. The components (`month-details`, `month-forms`, `month-rentals`) take ready data and functions that save; whoever connects them writes one function from the answer of the API into those types. Nothing here adds up an amount.
