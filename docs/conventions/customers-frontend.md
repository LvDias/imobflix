# Customers frontend, shared pieces

`frontend/features/customers/shared`, built by W0b on mocks and used by W1–W7. Behavior: `product/screens/phase-2-shared.md`. All of them can be seen in `/componentes/clientes` (test build).

## Data comes in by props

The routes of C1–C5 were not in the OpenAPI yet, so the pieces take functions and queries, and the prop types are only what a piece shows. The area writes the call with `api` in its own `api/` folder and maps the answer. Throw `ApiError` when it is refused: the pieces read `status`, `detail` and `retryAfter`. Return the promise of `invalidateQueries` from a write, so that focus moves after the list is updated.

| Piece | The area gives |
|---|---|
| `ContactSearch` | `search(query, signal)`. `query` is `{ text }` or, for a whole CPF or CNPJ, `{ document }`. A mobile number typed with digits only can also be a valid CPF (62999989970) and comes as `{ documentOrWhatsapp }`. Both go in the body of a POST, never in an address (A26). Without `customer:document` the piece never asks for `{ document }`, but still asks for `{ documentOrWhatsapp }`: the API must then look only at the WhatsApp (to agree with C1). Without `onCreate` there is no "Cadastrar novo cliente". `participantIds` shows "Já participa"; leave the current customer out inside `search` |
| `usePossibleMatches`, `PossibleMatches` | `find(person)`. See below |
| `LabelPicker`, `LabelBadge` | the query of labels. `labelColors` has the class and the pt-BR name of the 8 colors |
| `MemberPicker` | nothing: reads `GET /api/members`. `several` for a list. Ids are **member** ids, never the user id of `/api/me`; `useCurrentMember` gives the reader's |
| `Timeline` | `entries` (all pages in one list), the infinite query, `headingRef`, `onSave`, `onRemove`. `place="contact"` links the deal of each entry |
| `ActivitySheet` | `onSave`. "Registrar contato", and editing with `saved` |
| `FollowUpProvider` | `source` with every call (`reload` returns the promise of the refetch, and the sheet closes after it), and `fixed` when the page is of a customer or a deal |
| `useFollowUpSource` | nothing: the `source` of `FollowUpProvider` over the API of C1–C3, the same for the record, the card and the agenda. After a write it waits only for the lists whose key starts with `followUpsKey`, and refreshes the rest of `["customers"]` in the background |
| `FollowUpItem`, `NewFollowUpButton` | used under the provider. `handOver` adds "Passar para…", only for the list "Sem responsável" |
| `DocumentUpload` | `upload({ file, kind }, { onProgress, signal })`: use `sendWithProgress(onProgress)` and pass `signal`. Reload the list when it settles, also after a cancel: the file may have arrived. "De quem é?" goes in `children` |
| `TaxDocumentField`, `RgField`, `RgIssuerField`, `AddressFields` | a `FormProvider` with the names of `schemas/identity.ts` |

## Rules

- **Possible matches:** on submit, `if (await isNew(person)) save()`, inside the `try` that shows the form alert. Call `clear()` when name, WhatsApp or e-mail changes. "Cadastrar mesmo assim" saves without checking.
- **Documents:** `null` in `document` or `rg` means "keep": leave the field out of the request. `""` erases. Start with `null` when there is a saved value and `""` when there is none. `recordId` is the contact id. A company has no RG. In the record of W1, where the whole address is optional, put above `AddressFields`: "Preencha só o que você tiver. Nada aqui é obrigatório.". Requiring the fields to close a deal belongs to the schema of W4; `AddressFields` takes `fields` to show only what is missing, and `TaxDocumentField` takes `error` for "já está em outro cadastro" with its link.
- **Follow-ups:** put one `FollowUpProvider` per page, above every list, never inside a block that disappears when it is empty. `headingRef` must be a heading that stays when the list empties.
- **Dates:** `components/dates.ts` has "Hoje", "Amanhã", late and the conversion to an instant, in `America/Sao_Paulo`.

## To confirm when the routes exist

The values of `documentKindLabels` (C4), `reasons` of a match (C1), `form_name` and the `site_form` entry (C7), and the field names of a 422 of follow-ups and activities (C3): `action`, `due_on`, `due_time`, `assignee_id`, `contact_id`, `deal_id`; `kind`, `occurred_at`, `amount_cents`, `text`.
