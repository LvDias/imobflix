# Errors

Error types live only in `shared_kernel`, built with `thiserror`. The API responds:

```json
{ "error": { "code": "not_found", "message": "Registro não encontrado.", "field": null } }
```

`code` in English, `message` in pt-BR, `field` set on validation errors.

| Error | HTTP |
|---|---|
| Invalid field or broken business rule | 422 |
| Not logged in | 401 |
| No permission | 403 |
| Does not exist in this workspace (or unknown route) | 404 |
| HTTP method not allowed on the route (`method_not_allowed`) | 405 |
| Conflict or stale version | 409 |
| Limit reached | 429 |
| External service failed | 502 |

Internal errors return 500 with a generic message; details go to `tracing`, never to the client, and never with personal data.

Event consumers and repositories never put payload or column values into a `UseCaseError` message: those strings reach logs and `kernel.outbox.last_error`. Use the entity name or a fixed code.
