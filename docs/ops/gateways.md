# E-mail and WhatsApp gateways

How to choose and configure what sends the verification codes. Provider facts, exact payloads and sources: `docs/product/research/phase-1-evolution-resend.md`.

**Notice:** the WhatsApp gateway uses [Evolution API](https://github.com/evolution-foundation/evolution-api). Its licence asks for this notice to be visible to system administrators.

## Variables

The API reads them at startup and refuses to start if one is missing. No error message shows a value.

| Variable | Value |
|---|---|
| `EMAIL_GATEWAY` | `resend`. Only with `APP_ENV=development`: `mailpit`, or empty for memory |
| `RESEND_API_KEY` | key with sending permission only, restricted to our domain |
| `EMAIL_FROM` | `Imobflix <no-reply@our-domain>`, on the domain verified in Resend |
| `WHATSAPP_GATEWAY` | `cloud_api` or `baileys`. Only with `APP_ENV=development`: `mailpit`, or empty for memory |
| `EVOLUTION_URL` | address on the private network, such as `http://imobflix-evolution:8080` |
| `EVOLUTION_INSTANCE` | instance name |
| `EVOLUTION_API_KEY` | the **instance** key, never the global one. In `cloud_api` mode it is the Meta token |
| `EVOLUTION_WEBHOOK_KEY` | `openssl rand -hex 32`; the same value as `jwt_key` in the instance webhook. At least 32 characters |
| `MAILPIT_URL` | development only, such as `http://127.0.0.1:8025` |

There is no SMS gateway.

## Development

In Compose, e-mails and WhatsApp codes both land in Mailpit (`http://127.0.0.1:8025`). A WhatsApp code arrives as an e-mail to `<number>@whatsapp.localhost` with the subject `WhatsApp para +55…`. Nothing leaves the machine.

## Production setup

1. **Resend:** add the domain in the São Paulo region, then set SPF, DKIM and DMARC. The free plan stops at 100 e-mails a day.
2. **Evolution:** `deploy/compose.prod.yml` runs it on the private network, pinned, with its own database, the variables of section 1.2 and message storage off.
3. **Instance:** create it with the body of section 1.4. The webhook `url` is `http://imobflix-api:8080/api/webhooks/evolution`, on the private network, and `headers.jwt_key` is `EVOLUTION_WEBHOOK_KEY`. The public proxy answers 404 for `/api/webhooks/*`. If Evolution ever leaves this private network, it cannot reach the webhook, and `EVOLUTION_URL` must be https: the key travels in a header.
4. **`cloud_api`:** create the template `verification_code` in `pt_BR` directly with Meta (section 1.5) and wait for its approval.
5. **`baileys`:** scan the QR code with a dedicated number that can be lost. Meta can ban it.

To switch modes, change `WHATSAPP_GATEWAY`, `EVOLUTION_INSTANCE` and `EVOLUTION_API_KEY`, then restart the API.

## What to watch in the logs

No line has an address, phone, code or key. A Meta message id contains the phone number, so the log shows a hash of it (`message`), the same in the send and in its status.

| Log | Level | Do |
|---|---|---|
| `Resend refused the e-mail` | error | read `status` and `name` (section 2.3): key, domain or quota |
| `Resend failed for now` | warn | nothing if isolated; the API tries up to 3 times with the same key |
| `Evolution did not answer` | error | check that Evolution is up. `not_sent=false` means the message may have gone out |
| `WhatsApp message not sent`, `Refused` or `Unknown` | error | read `status` and `meta_code` (section 1.6): key, instance, template, payment or number restricted |
| `WhatsApp message not sent`, other outcomes | warn | number without WhatsApp, or a Meta limit |
| `the WhatsApp number is disconnected from Evolution` | error | `baileys`: scan the QR code again |
| `WhatsApp status`, `failed` | warn | Evolution gives no reason; look in Meta's panel |

Delivery status is only for diagnosis. It never confirms a phone, because Evolution accepts forged Meta statuses.
