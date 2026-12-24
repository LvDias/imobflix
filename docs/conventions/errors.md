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
| Write from a page that does not say which account it shows (`page_outdated`), `field` always null: nothing was written | 422 |
| Not logged in | 401 |
| No permission | 403 |
| Signed in, but without a workspace yet (`workspace_required`) | 403 |
| Signed in, but has to accept a new version of the terms first (`terms_outdated`): every route outside the lists of `app/src/terms_routes.rs`, before the account is checked | 403 |
| Asked for an agency while their creation is turned off (`agency_unavailable`) | 403 |
| Signing up while it is closed, without an invitation opened in this browser (`sign_up_closed`): the same whether or not the e-mail has a login | 403 |
| Signed in, with accounts but none active in this session (`workspace_choice_required`) | 403 |
| Does not exist in this workspace (or unknown route) | 404 |
| HTTP method not allowed on the route (`method_not_allowed`) | 405 |
| Conflict or stale version (`conflict`) | 409 |
| The tab shows an account that is no longer the active one (`workspace_changed`): nothing was read or written | 409 |
| The state of the record does not allow it (`refused`): the message says why, in pt-BR and without personal data | 409 |
| Anonymizing someone in a deal closed less than 5 years ago (`retention_period`): `error.closed_on` and `error.allowed_on` | 409 |
| Temporary limit (`rate_limited`), daily limit (`daily_limit_reached`), spending ceiling (`sending_unavailable`) | 429 |
| A limit with a code and a text of its own (`LimitReached`) | 429 with `retry_after`; 409 without it, when waiting does not help, as `photo_space_full` (the account) and `photo_server_full` (the server) |
| External service failed | 502 |

Every 429 variant takes `retry_after` (`time::Duration`) and the response carries `Retry-After` in whole seconds, rounded up, never below 1.

Internal errors return 500 with a generic message; details go to `tracing`, never to the client, and never with personal data.

Event consumers and repositories never put payload or column values into a `UseCaseError` message: those strings reach logs and `kernel.outbox.last_error`. Use the entity name or a fixed code.

Audit `changes` are built with `shared_kernel::AuditChanges`: `value` for ordinary fields, `masked` for CPF, CNPJ, bank data and Pix keys, `changed` for other private profile fields. Passwords, codes, tokens and secrets are left out entirely.
