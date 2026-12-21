# Phase 1 gateways: Evolution API (WhatsApp) and Resend (e-mail)

For the backend dev who writes the WhatsApp and e-mail gateways. Provider choice: `docs/delivery/decisions.md`.

- **All sources were read on 2026-12-21.** That is the access date of every link.
- **[tested]** = seen by running the pinned Evolution image locally, with a stub in place of Meta. No message was sent to real Meta, WhatsApp or Resend.
- **[source]** = read in the Evolution code at tag `2.3.8`, not run.
- **UNCONFIRMED** = no official source or test could settle it.

## Read this first

1. **HTTP 201 from Evolution does not mean the message was accepted.** In Cloud API mode, a Meta error comes back as 201 with the error as the body [tested]. Success is 201 **and** `key.id` present.
2. **Set these Evolution variables yourself.** The image ships a bundled `.env` with unsafe or stale defaults: a public default API key, all log levels, API keys exposed in webhooks, telemetry on, and an expired Graph API version (section 1.2).
3. **Plain text puts the code in Evolution's database**, and in its logs at default levels. The template does not [tested]. This matters for our rule against storing the plain code (section 1.7).
4. **Webhooks are weak evidence.** Evolution does not sign its webhooks or check Meta's signature. Use status for display and diagnosis only; never let it verify a phone.
5. **Resend rejects requests without a `User-Agent`** with 403. Set one explicitly on the HTTP client.

**Decisions for Luan**

| Topic | Why |
|---|---|
| Evolution licence | It requires a notice, visible to system administrators, that Evolution API is in use (section 1.1) |
| Resend and LGPD | Data is stored in the US, and Resend refuses to sign the ANPD standard clauses (section 2.7) |
| Baileys | Unofficial. WhatsApp's terms forbid auto-messaging and unauthorised non-personal use (section 1.8) |

## 1. Evolution API

### 1.1 Version and licence

- **Pin** `evoapicloud/evolution-api:v2.3.8@sha256:b2712c06caf333c7a7ade3bbbdd25f70c32abb74537ec75f786c24c99675deb3` ([Docker Hub](https://hub.docker.com/r/evoapicloud/evolution-api/tags)).
- 2.3.8 (2026-11-23) is the latest stable [release](https://github.com/evolution-foundation/evolution-api/releases). 2.4.0-rc3 is a prerelease.
- **Do not use `latest`.** It was pushed after 2.4.0-rc3 and is a different image from `v2.3.8`. Its content is UNCONFIRMED. The project's own compose file uses `latest`, and its [Docker page](https://docs.evolutionfoundation.com.br/evolution-api/install/docker.md) still shows `v2.1.1`; copy neither.
- **Do not go below 2.3.8 for Baileys.** It fixes instances that stay `open` but stop receiving, and drops about every 50 minutes ([changelog](https://github.com/evolution-foundation/evolution-api/blob/2.3.8/CHANGELOG.md)).
- **Licence:** Apache 2.0 plus conditions. Any project using it, closed source included, must show a clear notice that Evolution API is in use, visible to system administrators and reachable from the documentation or settings page. Otherwise a commercial licence may be required ([LICENSE](https://github.com/evolution-foundation/evolution-api/blob/2.3.8/LICENSE)).

The [official docs](https://docs.evolutionfoundation.com.br/llms.txt) describe 2.3.7 and are wrong in places. Their [sendTemplate page](https://docs.evolutionfoundation.com.br/evolution-api/send-template-message.md) shows a `textMessage` body, and their error format does not match the real one. Where they differ, this document follows the 2.3.8 behaviour.

### 1.2 Running it

Needs PostgreSQL and listens on 8080. Redis is optional: it ran with `CACHE_REDIS_ENABLED=false` and `CACHE_LOCAL_ENABLED=true` [tested]. Use a separate database from ours. Mount a volume at `/evolution/instances`, as the project's [compose file](https://github.com/evolution-foundation/evolution-api/blob/2.3.8/docker-compose.yaml) does.

| Variable | Set to | Why |
|---|---|---|
| `AUTHENTICATION_API_KEY` | a random secret | the bundled default is public |
| `AUTHENTICATION_EXPOSE_IN_FETCH_INSTANCES` | `false` | bundled as `true`, which puts the instance key in every webhook. In Cloud API mode that key **is the Meta access token** [tested] |
| `LOG_LEVEL` | `ERROR,WARN` | the bundled list logged the message text and the key; with this value neither appeared [tested, Cloud API mode] |
| `WA_BUSINESS_VERSION` | `v27.0` | bundled as `v20.0`, which [expired on 2026-09-24](https://developers.facebook.com/docs/graph-api/changelog/versions/). [Meta's example](https://developers.facebook.com/documentation/business-messaging/whatsapp/templates/authentication-templates/copy-code-button-authentication-templates) uses v27.0 |
| `WA_BUSINESS_TOKEN_WEBHOOK` | a random secret | bundled as `evolution` |
| `TELEMETRY_ENABLED` | `false` | otherwise it posts the called route and version to `log.evolution-api.com` ([source](https://github.com/evolution-foundation/evolution-api/blob/2.3.8/src/utils/sendTelemetry.ts)) |
| `SERVER_DISABLE_MANAGER`, `SERVER_DISABLE_DOCS` | `true` | less exposed surface |
| `SERVER_URL` | Evolution's base URL | used to build the Meta webhook address in the create response |
| `DATABASE_PROVIDER`, `DATABASE_CONNECTION_URI` | `postgresql`, the URI | required |

Keep Evolution on the private network. Only `/webhook/meta` needs to be public, and only in Cloud API mode.

### 1.3 Authentication

Header: `apikey: <key>`. There are two kinds of key ([guard source](https://github.com/evolution-foundation/evolution-api/blob/2.3.8/src/api/guards/auth.guard.ts)):

- **Global key** (`AUTHENTICATION_API_KEY`): every route. Use it only for administration.
- **Instance key** (`hash` in the create response): only routes of that instance. **Use this one in the gateway.** On another instance it gets 401 [tested].

### 1.4 Creating the instance

`POST /instance/create` with the global key. Returns 201. This is a one-time operations step, not something the gateway does.

**Cloud API** ([docs](https://docs.evolutionfoundation.com.br/evolution-api/integrations/cloudapi.md))

```json
{
  "instanceName": "otp-cloud",
  "integration": "WHATSAPP-BUSINESS",
  "token": "<permanent Meta access token>",
  "number": "<Meta phone_number_id, not the phone number>",
  "businessId": "<WhatsApp Business Account id>",
  "qrcode": false,
  "webhook": {
    "enabled": true,
    "url": "https://<our backend>/<path>",
    "headers": { "jwt_key": "<random secret>" },
    "byEvents": false,
    "base64": false,
    "events": ["MESSAGES_UPDATE"]
  }
}
```

- **The Meta token becomes the instance `apikey`.** Treat it as a Meta credential.
- `status` is `open` at once, even with a fake token [tested]. It does not prove that the credentials work.
- In the Meta app, register `<SERVER_URL>/webhook/meta` with `WA_BUSINESS_TOKEN_WEBHOOK` as the verify token.

**Baileys**

```json
{
  "instanceName": "otp-baileys",
  "integration": "WHATSAPP-BAILEYS",
  "token": "<random secret, becomes the apikey>",
  "qrcode": true,
  "webhook": {
    "enabled": true,
    "url": "https://<our backend>/<path>",
    "headers": { "jwt_key": "<random secret>" },
    "byEvents": false,
    "base64": false,
    "events": ["MESSAGES_UPDATE", "CONNECTION_UPDATE"]
  }
}
```

- The response's `qrcode` holds `base64`, `code` and `pairingCode`. Scan it with the sending phone. `GET /instance/connect/{instance}` gives a new one [source].
- `GET /instance/connectionState/{instance}` returns `{"instance":{"instanceName":"…","state":"close"}}` [tested]. It must be `open` before sending.
- If the phone logs out, someone has to scan again. Alert on `CONNECTION_UPDATE`.

A repeated name returns 403 [tested]. Later webhook changes go to `POST /webhook/set/{instance}`, wrapped as `{"webhook": {…}}` [source].

### 1.5 Sending

Number format: country code + area code + number, digits only, e.g. `5562900000000`.

**(a) Plain text: use in Baileys mode**

```http
POST /message/sendText/{instance}
apikey: <instance key>
Content-Type: application/json

{ "number": "5562900000000", "text": "Seu código é 123456. Ele vale por 10 minutos.", "linkPreview": false }
```

Do not send the code as text in Cloud API mode. Meta only allows it within 24 hours of the user's last message; otherwise it fails with [131047](https://developers.facebook.com/documentation/business-messaging/whatsapp/support/error-codes).

**(b) Template with copy-code button: Cloud API mode only**

```http
POST /message/sendTemplate/{instance}
apikey: <instance key>
Content-Type: application/json

{
  "number": "5562900000000",
  "name": "verification_code",
  "language": "pt_BR",
  "components": [
    { "type": "body", "parameters": [{ "type": "text", "text": "123456" }] },
    { "type": "button", "sub_type": "url", "index": "0",
      "parameters": [{ "type": "text", "text": "123456" }] }
  ]
}
```

- The code goes in **twice**, with at most 15 characters. `sub_type` is `url` even though the button copies ([Meta docs](https://developers.facebook.com/documentation/business-messaging/whatsapp/templates/authentication-templates/copy-code-button-authentication-templates)).
- Evolution forwards `components` unchanged, and the request it sent to the stub matches Meta's documented format [tested].
- In Baileys mode this route returns 500, `Method not available in the Baileys service` [tested].

**Creating the template.** Create it once, directly with Meta. Evolution's `/template/create` does not pass `message_send_ttl_seconds` [source].

```json
POST https://graph.facebook.com/v27.0/<WABA id>/message_templates
{
  "name": "verification_code",
  "language": "pt_BR",
  "category": "authentication",
  "message_send_ttl_seconds": 600,
  "components": [
    { "type": "body", "add_security_recommendation": true },
    { "type": "footer", "code_expiration_minutes": 10 },
    { "type": "buttons", "buttons": [{ "type": "otp", "otp_type": "copy_code", "text": "Copiar código" }] }
  ]
}
```

### 1.6 Responses and errors

**Success** [tested]: 201. Store `key.id`; it links the delivery webhook to the send.

```json
{
  "key": { "fromMe": true, "id": "wamid.…", "remoteJid": "5562900000000@s.whatsapp.net" },
  "message": { "conversation": "▶️verification_code◀️" },
  "messageType": "conversation",
  "messageTimestamp": 1797891796,
  "instanceId": "…",
  "status": "PENDING",
  "source": "unknown"
}
```

For plain text, `message` contains the code. **Never log this body.**

**Meta refusal** [tested]: also **201**, with no `key`:

```json
{ "message": "(#132001) Template name does not exist in the translation", "type": "OAuthException", "code": 132001, "error_data": { "details": "…" }, "fbtrace_id": "…" }
```

**Evolution errors:** `{ "status": 400, "error": "Bad Request", "response": { "message": … } }`. `message` can be a string, an array or a nested array, so do not parse it strictly.

| HTTP | Case | Gateway result |
|---|---|---|
| 201 with `key.id` | accepted [tested] | sent |
| 201 without `key.id` | Meta refused; read `code` [tested] | see the next table |
| 400 | invalid body [tested] | permanent |
| 400, `message[0].exists == false` | Baileys: number is not on WhatsApp [source] | permanent: ask the user to check the number |
| 400, `TypeError: Cannot read properties of undefined…` | Cloud API: Meta unreachable or no usable reply [tested] | **outcome unknown** |
| 400, other | Baileys send failure [source] | outcome unknown |
| 401 | wrong key [tested] | permanent, alert |
| 404 | instance does not exist [tested] | permanent, alert |
| 500 | Baileys instance never connected, or template sent in Baileys mode [tested] | not sent, alert |

Evolution has **no idempotency key** on these routes. When the outcome is unknown, an automatic retry can deliver the message twice. Prefer to let the user ask for a new code. Evolution also sets no timeout on its call to Meta [source], so set one in our client.

Meta codes worth handling ([full list](https://developers.facebook.com/documentation/business-messaging/whatsapp/support/error-codes)):

| Code | Meaning | Action |
|---|---|---|
| 131000, 131016 | unknown error / service unavailable | retry |
| 4, 80007, 130429 | app, account or throughput limit | retry later |
| 131056 | too many messages to the same number | wait before resending to that number |
| 131026 | undeliverable, e.g. not a WhatsApp number | permanent for that number |
| 190 | access token expired | alert |
| 131042 | payment problem | alert |
| 131048 | number restricted, possibly for spam | alert |
| 132000, 132001, 132015, 132016 | template parameters wrong, missing or unapproved, paused, disabled | alert |

Some failures, such as 131026, may only arrive later through the webhook.

### 1.7 Delivery status webhook

Evolution posts this to our URL [tested]:

```json
{
  "event": "messages.update",
  "instance": "otp-cloud",
  "data": {
    "messageId": "<Evolution's internal id>",
    "keyId": "wamid.…",
    "remoteJid": "5562900000000@s.whatsapp.net",
    "fromMe": false,
    "participant": "5562900000000@s.whatsapp.net",
    "status": "DELIVERED",
    "instanceId": "…"
  },
  "destination": "…", "date_time": "…", "server_url": "…", "apikey": null
}
```

Match on **`data.keyId`** = `key.id` from the send. Ignore `messageId` and `fromMe` (it was `false` for our own message). The event is configured as `MESSAGES_UPDATE` but arrives as `messages.update`. The payload contains the phone number, so do not log it.

| Meaning | Cloud API | Baileys [source] |
|---|---|---|
| accepted | `SENT` | `PENDING`, `SERVER_ACK` |
| delivered | `DELIVERED` | `DELIVERY_ACK` |
| read | `READ` | `READ`, `PLAYED` |
| failed | `FAILED` | `ERROR` |

`DELIVERED` and `FAILED` were tested. `SENT` and `READ` follow from [Meta's status values](https://developers.facebook.com/documentation/business-messaging/whatsapp/webhooks/reference/messages/status), which Evolution upper-cases.

**Limits of this webhook**

- `FAILED` comes **without a reason**. Evolution drops Meta's error code [tested].
- Statuses can be lost: if Evolution does not find the message in its database, it discards the update [tested with an unknown id]. A very fast status could hit this. Do not wait for `DELIVERED` to continue.
- `DELIVERED` may never come: Meta can send only `read`.
- Events can repeat or arrive out of order. Never move from delivered back to sent.

**Verifying the call.** Evolution does not sign the body. The options, set in the instance's `webhook.headers`:

- **`jwt_key` (recommended).** Evolution removes it from the headers and sends `Authorization: Bearer <JWT>`, HS256 signed with that key. Claims: `iat`, `exp` (10 minutes), `app: "evolution"`, `action: "webhook"`. The signature checked out against the key [tested]. Fix the algorithm to HS256 and check `exp`, `app` and `action`.
- **Any fixed header**, such as `X-Hook-Secret`, is sent as is [tested].

Both prove only that the caller knows the secret, not that the body is intact, so keep the call on the private network or TLS. Use the **instance** webhook: the global one (`WEBHOOK_GLOBAL_*`) sends no custom headers [source].

**Forged Meta statuses.** `POST /webhook/meta` accepts any caller. A forged status without a key or signature was accepted and forwarded to us, with a valid JWT [tested]. Meta does sign with [`X-Hub-Signature-256`](https://developers.facebook.com/documentation/business-messaging/whatsapp/webhooks/create-webhook-endpoint), but Evolution ignores it. If status ever drives a decision, check that signature before the request reaches Evolution.

**Retries** ([source](https://github.com/evolution-foundation/evolution-api/blob/2.3.8/src/api/integrations/event/webhook/webhook.controller.ts)): up to 10 attempts, starting at 5 s and capped at 300 s, with a 30 s timeout. **It never retries 400, 401, 403, 404 or 422.** Return 5xx for a temporary failure on our side.

**Where the plain code ends up**

| Mode | Evolution database | Evolution logs |
|---|---|---|
| Cloud API template | no, only the template name [tested] | not found, even at default levels [tested] |
| Cloud API text | **yes, even with `DATABASE_SAVE_DATA_NEW_MESSAGE=false`** [tested] | yes at default levels, no with `ERROR,WARN` [tested] |
| Baileys text | yes by default. `DATABASE_SAVE_DATA_NEW_MESSAGE=false` skips the insert after sending [source] | expected at default levels [source] |

For Baileys, set `DATABASE_SAVE_DATA_NEW_MESSAGE=false` and `DATABASE_SAVE_DATA_HISTORIC=false`. Whether another path still stores the text, and whether statuses still arrive, is UNCONFIRMED: check with a real test number.

### 1.8 Rate limits and Baileys risk

- **Evolution:** no request limit found in the code, and 60 quick requests all passed [tested]. Our own limits are the only protection.
- **Cloud API:** [80 messages per second](https://developers.facebook.com/documentation/business-messaging/whatsapp/throughput) per number by default, plus a limit per recipient (131056). New business portfolios start at [250 unique users per 24 hours](https://developers.facebook.com/documentation/business-messaging/whatsapp/messaging-limits).
- **Baileys:** no published limit; a safe rate is UNCONFIRMED. [WhatsApp's terms](https://www.whatsapp.com/legal/terms-of-service?lang=en) prohibit auto-messaging and any non-personal use not authorised by WhatsApp. Use a dedicated number that the business can afford to lose.

## 2. Resend

### 2.1 Sending

```http
POST https://api.resend.com/emails
Authorization: Bearer re_…
User-Agent: backend/1.0
Idempotency-Key: email-code/<challenge id>
Content-Type: application/json

{
  "from": "Nome <no-reply@mail.example.com>",
  "to": ["person@example.com"],
  "subject": "Seu código de verificação",
  "html": "<p>…</p>",
  "text": "…",
  "tags": [{ "name": "category", "value": "email_code" }]
}
```

Success: `{ "id": "<uuid>" }`. Store the id; webhooks return it as `data.email_id` ([send docs](https://resend.com/docs/api-reference/emails/send-email.md)).

- `User-Agent` is [required](https://resend.com/docs/api-reference/introduction.md); without it, 403. Rust's `reqwest` does not add one by default.
- Create an API key with sending permission only, [restricted to our domain](https://resend.com/docs/dashboard/api-keys/introduction.md).
- **Keep the code out of the subject and tags**: both are repeated in every webhook.

### 2.2 Idempotency

[Docs](https://resend.com/docs/dashboard/emails/idempotency-keys.md). The key has 1 to 256 characters and lasts 24 hours.

- Same key and same body: returns the original response and does not send again. Retrying is safe.
- Same key, different body: 409 `invalid_idempotent_request`.
- First request still running: 409 `concurrent_idempotent_requests`. Retry shortly.

Use **one key per code issued**, not per user. A new code is a new body and needs a new key. The body must also be identical on retry, so do not render a changing timestamp into it.

### 2.3 Errors

[Docs](https://resend.com/docs/api-reference/errors.md). The name `validation_error` appears under 400, 401 and 403, so classify by **status and name**.

| HTTP | Names | Action |
|---|---|---|
| 400 | `validation_error`, `invalid_idempotency_key` | permanent, our bug |
| 401 | `missing_api_key`, `restricted_api_key`, `validation_error` | permanent, alert |
| 403 | `validation_error` (e.g. unverified domain), `suspended_api_key`, `restricted_api_key`, `invalid_permission` | permanent, alert |
| 404, 405 | wrong path or method | permanent, our bug |
| 409 | `concurrent_idempotent_requests` | retry shortly |
| 409 | `invalid_idempotent_request` | permanent, our bug |
| 422 | `missing_required_field`, `invalid_parameter`, `invalid_attachment` | permanent |
| 429 | `rate_limit_exceeded` | retry after `retry-after` |
| 429 | `daily_quota_exceeded`, `monthly_quota_exceeded` | **do not loop**; alert |
| 500, 503 | `application_error`, `service_unavailable` | retry with the same key |

On a timeout, retry with the same key and body. Stop retrying once the code has expired.

### 2.4 Limits

- **10 requests per second per team**, across all keys. Headers: `ratelimit-limit`, `ratelimit-remaining`, `ratelimit-reset`, `retry-after` ([docs](https://resend.com/docs/api-reference/rate-limit.md)).
- **Free plan: 100 e-mails a day and 3,000 a month.** At 2 e-mails per sign-up, about 50 sign-ups in one day stop delivery. Pro is US$ 20 a month for 50,000 ([quotas](https://resend.com/docs/knowledge-base/account-quotas-and-limits.md)).
- Keep bounces under 4% and spam complaints under 0.08% (same page).

### 2.5 Webhooks

Useful [events](https://resend.com/docs/webhooks/event-types.md): `email.delivered`, `email.bounced`, `email.complained`, `email.failed`, `email.suppressed`, `email.delivery_delayed`.

```json
{
  "type": "email.delivered",
  "created_at": "2026-02-22T23:41:12.126Z",
  "data": { "email_id": "…", "to": ["…"], "from": "…", "subject": "…", "tags": { "category": "email_code" } }
}
```

`email.bounced` adds `data.bounce` with `type`, `subType` and `message`. After a hard bounce or a complaint, Resend [suppresses the address](https://resend.com/docs/webhooks/event-types.md).

**Verifying the signature** ([Resend](https://resend.com/docs/webhooks/verify-webhooks-requests.md), [Svix manual steps](https://docs.svix.com/receiving/verifying-payloads/how-manual)):

1. Take the **raw body**, before any JSON parsing.
2. Build `{svix-id}.{svix-timestamp}.{raw body}`.
3. The key is the secret without `whsec_`, **base64-decoded**.
4. Compute HMAC-SHA256 and encode it in base64.
5. `svix-signature` is a space-separated list such as `v1,<signature>`. Accept if any `v1` entry matches, comparing in constant time.
6. Reject old timestamps. Svix leaves the tolerance to us; 5 minutes is our suggestion.
7. Use `svix-id` to discard repeats; it stays the same across retries.

Test vector from the Svix page. These steps reproduced it:

```text
secret    whsec_plJ3nmyCDGBKInavdOK15jsl
id        msg_loFOjxBNrRLzqYUf
timestamp 1731705121
body      {"event_type":"ping","data":{"success":true}}
expected  v1,rAvfW3dJ/X/qxhsaXPOyyCGmRKsaKWcsNccKXlIktD0=
```

Failed deliveries are [retried](https://resend.com/docs/webhooks/retries-and-replays.md) after 5 s, 5 min, 30 min, 2 h, 5 h, 10 h and 10 h. An endpoint that keeps failing is disabled automatically, with an e-mail to the team.

**Testing without real mailboxes:** `delivered@resend.dev`, `bounced@resend.dev`, `complained@resend.dev`. They [count against the quota](https://resend.com/docs/dashboard/emails/send-test-emails.md).

### 2.6 Region

There is a **São Paulo** region (`sa-east-1`), besides `us-east-1`, `eu-west-1` and `ap-northeast-1`. Choose São Paulo when adding the domain; changing later means deleting and adding it again.

**The region controls only where mail is sent from. All account data stays in the United States**, whichever region is chosen ([docs](https://resend.com/docs/dashboard/domains/regions.md)). There is no EU or Brazil storage option.

### 2.7 LGPD

Facts:

- Addresses, content and logs are stored in the US for 30 days on Free, Pro and Scale. A sent e-mail cannot be deleted through the API or dashboard ([Resend GDPR page](https://resend.com/security/gdpr)). The code therefore stays there for 30 days, although it stops working after 10 minutes.
- [LGPD art. 33](https://www.planalto.gov.br/ccivil_03/_ato2015-2018/2018/lei/l13709.htm) allows international transfer only in listed cases. They include standard contractual clauses (II, b), specific and highlighted consent (VIII), and the needs of art. 7, II, V and VI (IX).
- ANPD's standard clauses must be adopted [without changes](https://www.gov.br/anpd/pt-br/assuntos/assuntos-internacionais/transferencia-internacional-de-dados) (Resolution CD/ANPD 19/2024).
- **Resend says it does not sign them** and cannot attach them to its DPA. Its DPA includes the EU clauses ([same page](https://resend.com/security/gdpr)). Whether ANPD recognises the EU clauses as equivalent is UNCONFIRMED.

**Before real users:** a lawyer should say which art. 33 case covers this transfer. Until then it is an open risk, not a settled point. In any case, list Resend and the transfer to the US in the privacy policy, and send only what the e-mail needs.

## 3. Still to test with real accounts

1. Cloud API: a real template send, and whether `pt_BR` and the button text are approved.
2. Baileys: QR connection, real send, the `exists: false` error, statuses with saving turned off, and Brazilian numbers with and without the ninth digit. Evolution rewrites some of them ([source](https://github.com/evolution-foundation/evolution-api/blob/2.3.8/src/utils/createJid.ts)).
3. Resend: a real send from the verified domain and a signed webhook.
