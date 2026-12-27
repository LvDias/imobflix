# Frontend

- `app/` holds routes only. Code lives in `features/<module>/{api,schemas,components}`, `components/ui` (shadcn), `components/shared`, `lib/`. A feature never imports from another feature.
- Data through TanStack Query over the typed `openapi-fetch` client. No `fetch` in `useEffect`. Filters and page live in the URL with nuqs.
- A simulated answer has a success that the contract gives to that route (`test/contract.ts`): a unit test and a scene fail when it does not. For a simulation of more than one route, `successOf(request)`. It does not check the fields of the body, nor the failures.
- Forms with React Hook Form and Zod, mirroring backend validation. A 422 maps to the field.
- Leaving a field never moves the page: the button under the mouse would slip away and the click would be lost. Reserve the line of a text that appears on blur; test with `clickLeavingTheField` of `e2e/click-leaving-the-field.ts`.
- A page that Next hides takes the focus from its field, and `register` would then save it as empty. `useQuietHiddenFields`, in `Providers`, keeps that blur from every form: a form needs nothing of its own, and nothing may count on a blur to save what was typed.
- Every screen has loading, empty and error states. WCAG 2.2 AA. Works at 360 px.
- The API is same-origin under `/api`; never store tokens in `localStorage`.
- The brand name lives in one place (`lib/brand.ts`).

## Focus

`components/shared/focus-next.ts` moves the focus after the screen changes: `useAfterRedraw`, `useRemovalLanding` (the row that had it is gone) and `focusNext`. To ask whether the person is still there, use `isFocusAround`, not `document.body`: a click in Safari leaves the focus on the page around the button. Never `requestAnimationFrame`.

## Licences of others

The build drops the notices from the code, so the site gives them in `/licencas.txt`, linked at the foot of the terms and of the privacy policy. `scripts/notices.ts` writes it from the installed packages.

- **After a change in the dependencies,** run `pnpm gen:notices` and commit the file. A test fails while it is old.
- **It stops** at a package without a licence text, or with a licence that is not in `onlyAskForTheNotice`. Read the licence before adding it there. GPL, LGPL, AGPL and MPL ask for more than a notice: ask first.
- **What no package tells** (a font, a component copied from another project, a library inside another one) goes in `byHand`, with its text in `scripts/notices/`. What `pdfjs-dist` brings already minified goes in `insidePdf`: the source maps in its package say what it is, and the script stops at a piece that is not there.
- `e2e/notices.spec.ts` compares the file with what the build really sent: the packages in the source maps, which only a build with `E2E_FIXTURES` has, and the fonts of the CSS. It does not see code that was copied into ours, nor what a library brings already minified.
- The API and the database run only on our server and nobody receives a copy, so they have no notice here. `backend/deny.toml` keeps out of the API the licences that would ask for more.

## Money, dates and phones

Shared fields keep text in the form; the schema of the feature turns it into what the API takes.

- **Money:** `MoneyField` + `parseMoney`/`formatMoney` (`components/shared/money.ts`). Dot is thousands, comma is decimal. `1234` and `1.234` are R$ 1.234,00 (`123400` cents); `1234,5` is R$ 1.234,50. It formats on blur; Enter before the blur gives the same cents. Refused (`undefined`): empty, letters, minus, more than 2 decimals, and dots that do not separate groups of 3 digits, with or without a comma (`1234.56`, `1.5`, `0.500`, `1.25,00`), which would otherwise be read as another amount. Check empty and limits in the schema. `formatMoney` takes cents ≥ 0 and gives no "R$", which is also the default value of the field. The label says "em reais", because the prefix is hidden from screen readers.
- **Date:** `DateField`, with `Controller`. The value is `YYYY-MM-DD`, `""` or `"incomplete"` (half typed, reported while typing: never treat it as empty). Check with `isValidDate`. "Today" is `businessDate()`, in `America/Sao_Paulo`.
- **Phone of a customer:** `InternationalPhoneField`, with `Controller`. The value is E.164 (`+5562999990000`) or `""`. Check with `isValidInternationalPhone`; show with `formatInternationalPhone`.
- **Notice with data:** a toast with an amount, a name or an e-mail that stays, or stays longer, goes through `leavesWithAccess` (`lasting-notice.ts`): it leaves when the person loses a permission or changes role in the same account. `PropertyForm` and the `RecordForm` of Financeiro already do it. Another account, the end of the session and a suspension open another document, which takes every notice. A notice that comes with a new document (`replaceDocument`) does it too, unless it is a warning. A notice that says that the text was lost has no data and stays. Limits: losing a single property or book, with the same permissions and role, takes no notice away; and a warning that joins what was done with the text that was lost stays whole, with the name that it may have.
- **Form in a sheet:** `FormSheet` with `FormSheetFooter` as the last item inside the `<form>`. Pass `dirty` to the footer, and closing asks before discarding. After a save, close it by changing `open`: while it leaves the screen, what is in it takes no press. In the `catch`, `useLateFailure` comes first: when the sheet was discarded while sending, it says in a toast that the request failed and returns true. `RecordForm` and `useEnding` already do the same.
- **Masked personal data:** `SensitiveField`. `recordId` is the id of the person shown: when it changes, a revealed value is forgotten.

## Finance area

Everything shared is in `features/finance/shared`; an area imports from there and never from another area. Behavior: `docs/product/screens/phase-3-shared.md`.

- **Page:** `FinancePage` gives title, book, period, area navigation and the states without a book, and hands `{ book, period }` to its children. `period` is `"month"`, `"month-or-year"` (Lançamentos) or `"year"`; leave it out where the page has none. Pages without a single book in the address (Ajustes, Comissões, Conciliação) build on `FinanceHeader`, `BookPicker`, `PeriodPicker`, `NoBooks` and `BookNotFound`.
- **Book outside `FinancePage`:** `useOpenBook(books)`, `BookContent` and `Showing` (`open-book.tsx`) choose the book of the address, turn a 404 into "Livro não encontrado" and forget the answers of the lost book. `features/finance/settings` is the example.
- **Requests:** `answered(api.GET(..))` gives the `data` of the answer or throws `ApiError`. `useBooks()` is the list of books and `useCatalog(book.id)` the only reading of categories, subcategories, accounts and cards. It has only what can be chosen now.
- **Data:** query keys start with `financeKey(book.id)`: the "Mostrando…" announcement waits for them. Use `placeholderData: keepWithinBook(book.id)`, so the old month stays dimmed but another book's numbers never show. After any change, invalidate `["finance"]`.
- **Block:** `FinanceBlock` draws skeleton, error and dimmed states of one query, one per part of the page. A 404 turns the whole page into "Livro não encontrado", so use it for the book's own routes, not for one record.
- **Fixed book:** `bookFixed` of `FinancePage` shows the book as text, for a page with steps that belong to it (Importar extrato).
- **Links:** `useFinanceAddress().href(path, params)` carries book and period. A filter that belongs to a book must be in `withoutBookFilters`, or it survives a change of book.
- **Amounts:** `Money` shows cents; a negative number is red, because only a result or a balance can be negative. The amount of an entry is positive and gets its sign from `entryGroups`. `formatShare` cuts percentages; the whole must be above zero. Forms use `amountSchema` and `dateSchema`.
- **Create and edit:** `RecordSheet` with a `RecordForm` inside. `RecordForm` sends once, invalidates `["finance"]`, shows the toast (`done` may be made from the answer), closes, and handles 404 (gone), 409 `conflict` (Recarregar), 409 `refused` (message of the API) and 422 (the form field with the API name, which must draw its error). A save that may have been done says so (`isUnconfirmed`) and reads the lists again, without closing. A failure that arrives after the sheet was closed becomes a toast. `removal` adds the confirmed removal, with `choice` inside the dialog. `fieldNames` maps the field of the API to the one of the form (`sender.category`), and every mapped field must be able to draw its error. `arriving` says that a field to fill in still loads (`useCategoriesArriving`): "Salvar" waits for it and gives up when the person changes something, starts to leave or goes to another page, where a lasting notice says that nothing was saved (`useLateSubmit`). `doneAction` puts a button in the toast, and `doneTone` makes it a warning when the answer is not what the person asked for. Three things stay with the area: keep the record as it was opened (`useState(record)`), or a reload behind the sheet would send a newer version than the one on screen; send back in a `PUT` what the form does not show (`external_reference`); and take the `action_id` from `useActionId()`, which repeats it for the same content and gives another when the content changes, because the API answers a repeated id with the first record.
- **Fields:** `nameSchema` (60 characters) and `textSchema(max)` count characters as the API does. `unsignedBalanceSchema` accepts zero, for a balance whose sign is another field. `choiceSchema`, `billingDaySchema`, `TextField` and `ExternalReference` are shared too.
- **Lists and actions:** `rows.tsx` (`NewButton`, `RowButton`, `Rows`), `SelectField` with `optionsOf` (or its own `<option>` groups as children, such as `CategoryChoices`), `LastRecords` for the last payments inside a sheet, and `useRecordAction` for an action on a saved record outside the form (undo, deactivate): it sends once, shows the toast, closes and handles 404. `entriesOf(book, date, search)` of `useFinanceAddress` links to the entry of a payment.
- **Side of a transfer:** `SideFields` (category, subcategory and account of one book, with the suggested category), `transferSchema`, `transferInput`, `sideOf` and `transferFieldNames` (`schemas/transfer.ts`), and `suggestions.ts`. Lançamentos and Conciliação use them.
- **Counts:** `useChargeNotices` is one request for the menu numbers and the block of Início. `useCommissionCounts` has the commissions to review and pending; ask only for who sees Comissões.
- **States:** `StatusBadge` with the maps in `statuses.ts`.
- **Chart:** the library is downloaded with `useLateFile` (`components/shared`), and the numbers stay in reach if it does not come. `MonthlyChart`, with `fact` as the sentence screen readers hear. `accumulated` with an opening balance is never all zeros: a page whose year has no entries shows its own text.
- **Address of Lançamentos:** `ano`, `mes` (`todos` for the year), `busca`, `grupo` (`slug` of `entryGroups`, or `receita,gasto` or `investimento,resgate`), `categoria`, `subcategoria`, `forma`, `situacao` (`efetivado`, `aguardando`, `cancelado` or `contados`), `origem` (`conta-{id}` or `cartao-{id}`), `comissao` (the entries of one commission, in every date), `lancamento` (only that entry, by its id; a change of filter leaves it), `pagina` and `novo=1`. Resumo, Metas, Avisos, Dívidas and Patrimônio link to them, and `e2e/finance-links.spec.ts` follows each link. A value it does not know is ignored.
- **Address of Conciliação:** `livro` (company), `pessoal`, `ano`, `ver=pareados` and `pagina`. `pessoal` leaves with a change of book.
- **Invoice of an entry:** `InvoiceOfEntry` shows it and moves the entry; Cartões and Lançamentos use the same.
- **Page title:** children of `/financeiro` get "· Financeiro" from the layout; `/financeiro` itself must write it.
