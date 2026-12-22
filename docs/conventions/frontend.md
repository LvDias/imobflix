# Frontend

- `app/` holds routes only. Code lives in `features/<module>/{api,schemas,components}`, `components/ui` (shadcn), `components/shared`, `lib/`. A feature never imports from another feature.
- Data through TanStack Query over the typed `openapi-fetch` client. No `fetch` in `useEffect`. Filters and page live in the URL with nuqs.
- Forms with React Hook Form and Zod, mirroring backend validation. A 422 maps to the field.
- Every screen has loading, empty and error states. WCAG 2.2 AA. Works at 360 px.
- The API is same-origin under `/api`; never store tokens in `localStorage`.
- The brand name lives in one place (`lib/brand.ts`).

## Money, dates and phones

Shared fields keep text in the form; the schema of the feature turns it into what the API takes.

- **Money:** `MoneyField` + `parseMoney`/`formatMoney` (`components/shared/money.ts`). Dot is thousands, comma is decimal. `1234` and `1.234` are R$ 1.234,00 (`123400` cents); `1234,5` is R$ 1.234,50. It formats on blur; Enter before the blur gives the same cents. Refused (`undefined`): empty, letters, minus, more than 2 decimals, and dots that do not separate groups of 3 digits, with or without a comma (`1234.56`, `1.5`, `0.500`, `1.25,00`), which would otherwise be read as another amount. Check empty and limits in the schema. `formatMoney` takes cents ≥ 0 and gives no "R$", which is also the default value of the field. The label says "em reais", because the prefix is hidden from screen readers.
- **Date:** `DateField`, with `Controller`. The value is `YYYY-MM-DD`, `""` or `"incomplete"` (half typed: never treat it as empty). Check with `isValidDate`. "Today" is `businessDate()`, in `America/Sao_Paulo`.
- **Phone of a customer:** `InternationalPhoneField`, with `Controller`. The value is E.164 (`+5562999990000`) or `""`. Check with `isValidInternationalPhone`; show with `formatInternationalPhone`.
- **Form in a sheet:** `FormSheet` with `FormSheetFooter` as the last item inside the `<form>`. Pass `dirty` to the footer, and closing asks before discarding. After a save, close it by changing `open`.
- **Masked personal data:** `SensitiveField`. `recordId` is the id of the person shown: when it changes, a revealed value is forgotten.
