# Errors

Error types live only in `shared_kernel`, built with `thiserror`. The API responds:

```json
{ "error": { "code": "not_found", "message": "Registro não encontrado.", "field": null } }
```

`code` in English, `message` in pt-BR, `field` set on validation errors.

| Error | HTTP |
|---|---|
| Invalid field or broken business rule | 422 |
| Text that the database cannot keep, like a null character, `field` always null: `From<sqlx::Error>` answers it for every route | 422 |
| Closing a deal with missing data (`closing_incomplete`): the list comes in `error.missing` | 422 |
| Merging a buyer with a seller of the same deal (`opposite_sides`): the deal comes in `error.deal` | 422 |
| Verification code that cannot be used, `field: "code"` (`code_invalid`, `code_expired`, `code_blocked`) | 422 |
| Write from a page that does not say which account it shows, or a change of a member without what the screen showed (`page_outdated`), `field` always null: nothing was written | 422 |
| Not logged in | 401 |
| No permission | 403 |
| Signed in, but without a workspace yet (`workspace_required`) | 403 |
| Signed in, but has to accept a new version of the terms first (`terms_outdated`): every route outside the lists of `app/src/terms_routes.rs`, before the account is checked | 403 |
| Asked for an agency while their creation is turned off (`agency_unavailable`) | 403 |
| Signing up while it is closed, without an invitation opened in this browser (`sign_up_closed`): the same whether or not the e-mail has a login | 403 |
| In our team, with the two steps off or set up again since we added the person (`two_factor_required`): only under `/api/platform` | 403 |
| In our team, without a valid entry in this session (`platform_entry_required`): only under `/api/platform` | 403 |
| Signed in, with accounts but none active in this session (`workspace_choice_required`) | 403 |
| The active account is suspended (`account_suspended`): every route of that account, the chat included, and creating another account while the own one is suspended | 403 |
| Does not exist in this workspace (or unknown route) | 404 |
| Anything under `/api/platform` for who is not of our team, whatever is wrong with the request: "Area of our team" in `auth-base.md` | 404 |
| HTTP method not allowed on the route (`method_not_allowed`) | 405 |
| Conflict or stale version (`conflict`) | 409 |
| The tab shows an account that is no longer the active one (`workspace_changed`): nothing was read or written | 409 |
| Importing a statement with a commission that is no longer as the person saw it (`commission_changed`): nothing was saved, and the person chooses it again | 409 |
| The state of the record does not allow it (`refused`): the message says why, in pt-BR and without personal data | 409 |
| Saving a development with the name of another one in the same city (`same_name`): it comes in `error.development`, and the same request with `accepts_same_name` saves it | 409 |
| Confirming a commission whose money may already be in the book (`similar_income`): the nearest income comes in `error.similar_income`, and the same request with its id in `similar_income_id` saves it | 409 |
| The month of a rental does not allow it: `error.reason` says why, `month_changed` (code `conflict`), `person_erased`, `receipt_returned` or `has_records` (code `refused`) | 409 |
| Anonymizing someone in a deal closed less than 5 years ago (`retention_period`): `error.closed_on` and `error.allowed_on` | 409 |
| Temporary limit (`rate_limited`), daily limit (`daily_limit_reached`), spending ceiling (`sending_unavailable`) | 429 |
| A limit with a code and a text of its own (`LimitReached`) | 429 with `retry_after`; 409 without it, when waiting does not help, as `dashboard_limit` (the person), `photo_space_full` (the account), `photo_server_full` and `server_full` (the server) |
| The body did not arrive in time (`body_too_slow`) | 408 |
| External service failed | 502 |
| Too many bodies arriving at the same time in the API (`server_busy`) | 503 |

Bodies (`app/src/bodies.rs`), for every route, also the ones that enter later:

- 256 KB, unless the route sets its own `DefaultBodyLimit`: the files, the form of a site (16 KB) and the confirmation of a statement (2 MB). A longer one answers 422.
- 20 seconds from the arrival of the request to the last byte. The files, and the confirmation of a statement, have `FILE_UPLOAD_SECONDS` and a place in `FILE_ROUTES` instead.
- A small body, up to 16 KB with `Content-Length`: 200 at the same time per IP address (429 `rate_limited`) and 2,000 in all. A larger one, or one that does not say its size: 30 per address and 400 in all. The two are counted apart. Known limit: these numbers are per address, so many addresses at the same time are a matter for what stands before the server.
- A refusal by these limits keeps the CORS headers of the route, so the site of a form can read it.
- The place is held only until the body arrived. A refusal that does not need the body, like 401, comes first.
- The requests that the tools of the assistant make inside the API are not counted: the question already was.

Every 429 variant, and `server_busy`, takes `retry_after` (`time::Duration`) and the response carries `Retry-After` in whole seconds, rounded up, never below 1.

Internal errors return 500 with a generic message; details go to `tracing`, never to the client, and never with personal data.

Event consumers and repositories never put payload or column values into a `UseCaseError` message: those strings reach logs and `kernel.outbox.last_error`. Use the entity name or a fixed code. An error of the database becomes one without the value that it refused or could not read (`From<sqlx::Error>`); of the storage, only the status and the code of its answer.

Each line that a request writes has its method and the model of its route (`/api/contacts/{id}`), never the address: it may have an id, a search or the key of a form. A path that is no route is `unknown`. A task that a request starts keeps this with `.in_current_span()`.

Audit `changes` are built with `shared_kernel::AuditChanges`: `value` for ordinary fields, `masked` for CPF, CNPJ, bank data and Pix keys, `changed` for other private profile fields. Passwords, codes, tokens and secrets are left out entirely.
