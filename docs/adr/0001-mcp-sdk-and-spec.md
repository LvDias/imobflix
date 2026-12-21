# ADR 0001: MCP SDK and specification revision

- **Status:** Proposed
- **Date:** 2026-12-21
- **Phase:** 5 (MCP)
- **Decider:** Luan

All sources were read on 2026-12-21. "Tested" means it ran in a throwaway spike on that date. **UNCONFIRMED** marks what could not be verified.

## Context

The brief (section 10) asks for a separate `backend/mcp` binary that calls our API over HTTP. It must speak stateless Streamable HTTP on specification 2026-07-28, accept clients of the previous revision, and support OAuth 2.1 with PKCE, Client ID Metadata Documents (CIMD), Dynamic Client Registration (DCR) and personal tokens.

What changed in [2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28/changelog) that affects us:

- The `initialize` handshake and `Mcp-Session-Id` are gone. Every request carries its version and client capabilities in `_meta`, plus the `MCP-Protocol-Version`, `Mcp-Method` and `Mcp-Name` headers.
- Servers must implement `server/discover`.
- Server-initiated requests are replaced by results of type `input_required`.
- DCR is deprecated in favour of CIMD. It stays in the specification for [at least twelve months](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization/client-registration) after that revision.
- Authorization servers should return `iss` in authorization responses ([RFC 9207](https://datatracker.ietf.org/doc/html/rfc9207)).

A server [may serve both eras on one endpoint](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning).

## Decision

1. Use **`rmcp` 3.x** (3.16.0, released 2026-12-17) for the protocol and transport.
2. Serve **2026-07-28 and 2025-11-25 from the same endpoint**, both without sessions.
3. **Build the OAuth authorization server ourselves**, inside the API. rmcp does not provide one.
4. Support CIMD first and DCR as the fallback.

## Does rmcp support 2026-07-28?

**Yes for the protocol and for OAuth clients. No for the authorization server.**

[`rmcp`](https://crates.io/crates/rmcp) is the official SDK, rated [Tier 1](https://modelcontextprotocol.io/docs/sdk), under Apache-2.0. Its `ProtocolVersion::LATEST` is `2026-07-28`.

| Requirement | rmcp 3.16.0 | Evidence |
|---|---|---|
| Stateless Streamable HTTP | Yes | Tested. 2026-07-28 is always stateless; `legacy_session_mode = false` makes older versions stateless too ([docs](https://docs.rs/rmcp/latest/rmcp/transport/streamable_http_server/tower/struct.StreamableHttpServerConfig.html)) |
| `server/discover` | Yes | Tested. Returned all supported versions |
| Previous revision on the same endpoint | Yes | Tested. `initialize` with 2025-11-25, then `tools/call`, with no session header |
| Unsupported version | Yes | Tested. HTTP 400, code `-32022`, with the supported list |
| Header and body mismatch | Yes | Tested. HTTP 400, code `-32020` |
| `Host` and `Origin` validation | Yes, needs configuration | Tested for `Host` (403). Only loopback hosts are allowed by default; `Origin` checking is **off** by default |
| Body size limit | Yes | `max_request_body_bytes` |
| PKCE, CIMD, DCR, `resource`, `iss` | **Client side only** | [OAuth guide](https://github.com/modelcontextprotocol/rust-sdk/blob/main/docs/OAUTH_SUPPORT.md): the `auth` feature is for clients |
| Authorization server | **No** | Only demo code under [`examples/servers`](https://github.com/modelcontextprotocol/rust-sdk/tree/main/examples/servers/src) |
| Validating a bearer token on the server | **No** | We add a tower/axum layer. Tool handlers can read the HTTP request parts |

### Configuration to use

```toml
rmcp = { version = "3.16", default-features = false, features = ["server", "macros", "transport-streamable-http-server"] }
```

- **`default-features = false` is required.** The default features include `chrono`, which our decisions rule out (RUSTSEC-2026-0543). The spike built without it and passed `cargo deny` with our `deny.toml` for advisories, bans and sources; every dependency licence was accepted.
- Do not enable `auth`. It adds `reqwest` and `oauth2` for a client role we do not have.
- `legacy_session_mode = false`, `json_response = true`, `NeverSessionManager`.
- Set `allowed_hosts` to the real domain, and set `allowed_origins`.
- Override `supported_protocol_versions` to `2025-11-25` and `2026-07-28`. The default also advertises three older revisions we would not test.
- Set the server name and version. The default identifies itself as `rmcp`.

## What we must build

### In the API (authorization server)

It belongs here because sign-in, workspaces and consent already live here.

| Piece | Notes |
|---|---|
| `/.well-known/oauth-authorization-server` | [RFC 8414](https://datatracker.ietf.org/doc/html/rfc8414). Must list `code_challenge_methods_supported: ["S256"]`, otherwise clients must refuse to proceed. Also `client_id_metadata_document_supported: true`, `none` in `token_endpoint_auth_methods_supported`, `registration_endpoint`, `authorization_response_iss_parameter_supported: true`, and `offline_access` in `scopes_supported` |
| Authorization endpoint and consent screen | Requires our login. The user picks workspace, modules and read or write. Must show the redirect hostname, with a warning for localhost-only clients |
| Token endpoint | `application/x-www-form-urlencoded`. Single-use short-lived codes, PKCE S256, exact redirect match, `resource` checked and bound as audience |
| Refresh tokens | [Must rotate for public clients](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization/security-considerations). Reuse of an old token revokes the connection. Return `invalid_grant` when no longer valid |
| CIMD fetcher | Fetches a URL supplied by a stranger, so it needs SSRF protection: HTTPS only, no private or loopback address after DNS resolution, no redirects, size and time limits. Checks that `client_id` equals the URL. Caches by HTTP headers |
| DCR endpoint | [RFC 7591](https://datatracker.ietf.org/doc/html/rfc7591). Unauthenticated writes, so rate-limit it and expire unused clients |
| `iss` in every authorization response | Success and error. Exact string match with the metadata `issuer` |
| Personal tokens | Same bearer check, with scope, expiry and revocation |
| Connections: list and revoke | Per connection, with the assistant name for audit |

### In `backend/mcp` (resource server)

- `/.well-known/oauth-protected-resource` ([RFC 9728](https://datatracker.ietf.org/doc/html/rfc9728)). Its `resource` must equal the URL the user types, path included.
- `401` with `WWW-Authenticate: Bearer resource_metadata="…", scope="…"`, and `403` with `insufficient_scope`. Do not list `offline_access` in either place.
- Token validation, including audience, on every request.
- The preview and confirm step, rate limits and tool descriptions. These are product rules, not SDK features.

### Do not forward the client's token to our API

The brief says the MCP binary calls the API "with the user's identity". The specification says an MCP server [must not pass through the token it received](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization/security-considerations).

**Proposal:** access tokens are opaque and stored as hashes. The MCP binary sends the token to an internal API endpoint, authenticated as a service. That endpoint validates it and returns the scopes plus a short-lived internal token whose audience is the API. The MCP binary uses only that second token. Revocation takes effect once the last internal token expires, so keep its lifetime to about a minute.

### Routing

Both `.well-known` paths sit at the root of the domain, outside `/api`. Caddy needs explicit routes for them and for `/mcp`.

## What the assistants expect

| Assistant | Verified in vendor documentation |
|---|---|
| Claude | [Connector guidance](https://claude.com/docs/connectors/building/elicitation) says to target 2026-07-28 **and** keep older versions on the same endpoint, because some connections still use `initialize`. The [overview](https://claude.com/docs/connectors/building) lists authorization support only up to 2025-11-25. [Uses CIMD](https://claude.com/docs/connectors/building/authentication) only when both metadata values above are present, otherwise DCR. OAuth endpoints get 10 s to answer. Claude Code needs any port accepted on `localhost` and `127.0.0.1` callbacks. A fixed bearer token in a header is supported on custom connectors |
| ChatGPT | [Prefers CIMD](https://developers.openai.com/apps-sdk/build/auth), also supports DCR. Returning `iss` gives it a stable redirect URI. Whether it speaks 2026-07-28 on the transport is UNCONFIRMED |
| Gemini | [Google's help](https://support.google.com/gemini/answer/17209137) requires a personal account. Its registration method and protocol version are UNCONFIRMED |
| Muse | Not researched here. UNCONFIRMED |

Exact redirect matching has one exception: the port is ignored for loopback addresses, as Claude Code requires.

## Alternatives considered

- **2026-07-28 only.** Simpler, but older clients cannot connect, and Claude's own documentation advises against it.
- **An external identity provider** (Keycloak, Auth0 and similar). Avoids writing OAuth endpoints, but adds a service, a second login and custom work for workspace and module consent. Reconsider if the security review finds our server too costly. CIMD support in these products was not researched.
- **TypeScript SDK.** Also Tier 1, but adds a second backend language with no protocol gain.

## Consequences

- The protocol is a small task. **The authorization server is most of the Phase 5 effort** and follows the Full track with `security-qa`.
- rmcp shipped four minor versions between 2026-12-09 and 2026-12-17. Commit the lockfile and update deliberately.
- Our tests must cover both revisions for every tool.
- DCR can be removed later. Keep it isolated and measure its use.

## Risks

| Risk | Mitigation |
|---|---|
| Mistakes in a self-written OAuth server | Small scope (authorization code and refresh only), `security-qa`, negative tests per rule above |
| SSRF through CIMD | Rules above, with tests against private addresses and DNS rebinding |
| CIMD is still an IETF draft | Keep it behind one function |
| Specification changes | rmcp isolates most of them |

## Not verified

- No real assistant was connected. The spike used `curl` on localhost, without OAuth.
- `subscriptions/listen`, `input_required` results and SSE responses were not exercised. The first tool set does not need them.
