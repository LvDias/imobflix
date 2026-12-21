# Frontend

- `app/` holds routes only. Code lives in `features/<module>/{api,schemas,components}`, `components/ui` (shadcn), `components/shared`, `lib/`. A feature never imports from another feature.
- Data through TanStack Query over the typed `openapi-fetch` client. No `fetch` in `useEffect`. Filters and page live in the URL with nuqs.
- Forms with React Hook Form and Zod, mirroring backend validation. A 422 maps to the field.
- Every screen has loading, empty and error states. WCAG 2.2 AA. Works at 360 px.
- The API is same-origin under `/api`; never store tokens in `localStorage`.
- The brand name lives in one place (`lib/brand.ts`).
