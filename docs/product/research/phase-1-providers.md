# Phase 1 providers and external facts

Verifies the `[confirmar]` items and provider questions (Q4, Q12) in `docs/product/phase-1.md`.

- **All sources were read on 2026-12-21.** That is the access date of every link below.
- **UNCONFIRMED** = no official source could be read. **(third party)** = the source is not the vendor or the authority.
- Prices exclude Brazilian taxes. USD is converted at R$ 5.6759, the [Banco Central PTAX](https://olinda.bcb.gov.br/olinda/servico/PTAX/versao/v1/odata/CotacaoDolarPeriodo(dataInicial=@a,dataFinalCotacao=@b)?@a=%2712-21-2026%27&@b=%2712-21-2026%27&$format=json) sell rate of 2026-12-21.

## Recommendation for Luan

| Channel | Provider | Unit price | 100 sign-ups/month | 1,000 sign-ups/month | Main reason |
|---|---|---|---|---|---|
| WhatsApp | Meta Cloud API, direct | R$ 0.035 | R$ 3.50 | R$ 35.00 | no intermediary fee |
| SMS | AWS End User Messaging | US$ 0.03 (R$ 0.17) | R$ 5.11 | R$ 51.08 | low price, no minimum found, São Paulo endpoint, spending cap |
| E-mail | Amazon SES | US$ 0.16 per 1,000 (Essentials) | R$ 0.18 | R$ 1.82 | cheapest, São Paulo endpoint, SMTP |
| **Total** | | | **about R$ 9** | **about R$ 88** | |

These are estimates. Assumptions, to replace with real numbers: per sign-up, 1 WhatsApp message, 0.3 SMS (fallback and resends) and 2 e-mails. One SMS is one segment. Abuse is not included.

**What to decide or start now**

1. **Start the Meta business verification early.** It is the longest dependency we do not control, and authentication templates appear to depend on it (section 1). It needs company documents; a CNPJ is the usual one for Brazil.
2. **Hire nothing yet.** The recommendation keeps to Q4: build with the fakes. Creating these accounts needs Luan's GO.
3. **Before the first deploy, test real delivery** of SMS on Vivo, Claro and TIM. The published prices say nothing about delivery rate.

**Alternatives**

| Alternative | When it makes sense | 100 / 1,000 sign-ups |
|---|---|---|
| Infobip for SMS | failover to SMS in one API, or a registered sender name | R$ 4.99 / R$ 49.91 (SMS only) |
| Zenvia for SMS | contract, support and invoice in Brazil | R$ 100 / R$ 100 (smallest package) |
| Twilio Verify for WhatsApp and SMS | least code; Twilio generates and checks the code | about R$ 42 / R$ 424 |
| Resend or Postmark for e-mail | simpler setup than AWS | R$ 0 to 114, see section 4 |

Twilio Verify would also replace the HMAC-stored code required by criteria 3 and 4 with one held by Twilio.

## 1. WhatsApp authentication templates (Meta Cloud API)

### Price

- Authentication messages to Brazil cost **R$ 0.0350** or **US$ 0.0068** each, on the rate cards effective 2026-10-01. The first volume discount starts above 500,000 messages a month. Source: BRL and USD rate cards linked from [Meta pricing](https://developers.facebook.com/documentation/business-messaging/whatsapp/pricing).
- Meta charges only for **delivered** messages. ([Meta pricing](https://developers.facebook.com/documentation/business-messaging/whatsapp/pricing))
- Brazil has no authentication-international rate ("n/a" on the same rate cards).
- New rate cards take effect on 2027-01-01. The page's list of changes does not name Brazil. The BRL file for that date was not opened: check it before budgeting. ([Meta pricing](https://developers.facebook.com/documentation/business-messaging/whatsapp/pricing))
- Billing in BRL is available to directly integrated businesses whose Sold-To country is Brazil. Those customers must move all accounts to BRL by 2027-06-30, or Meta stops delivering from the non-BRL ones on 2027-07-01. **Create the account in BRL from the start.** ([Meta pricing](https://developers.facebook.com/documentation/business-messaging/whatsapp/pricing#billing-localization-for-brazil))

### Requirements

| Item | Finding | Source |
|---|---|---|
| Template | Mandatory for codes sent by WhatsApp. Body text is fixed; we only choose the security line, the expiry line and the button. | [Authentication templates](https://developers.facebook.com/documentation/business-messaging/whatsapp/templates/authentication-templates/authentication-templates) |
| Button | **Copy code** fits our web app. One-tap and zero-tap need an Android app. iOS 26+ suggests the code on the keyboard with no work from us. | same |
| Code | Up to 15 characters; our 6 digits fit. Expiry text accepts 1 to 90 minutes. | [Copy code](https://developers.facebook.com/documentation/business-messaging/whatsapp/templates/authentication-templates/copy-code-button-authentication-templates), [Authentication templates](https://developers.facebook.com/documentation/business-messaging/whatsapp/templates/authentication-templates/authentication-templates) |
| Undelivered messages | Dropped after a time limit: 10 minutes by default, configurable from 30 seconds to 15 minutes. | [Time-to-live](https://developers.facebook.com/documentation/business-messaging/whatsapp/templates/time-to-live) |
| Opt-in | Required before messaging a user. Meta's example is letting the user choose the channel. | [Best practices](https://developers.facebook.com/documentation/business-messaging/whatsapp/templates/authentication-templates/authentication-best-practices) |
| Phone number | Must be ours, with area code, and able to receive a call or SMS. Short codes are not accepted. | [Phone numbers](https://developers.facebook.com/documentation/business-messaging/whatsapp/business-phone-numbers/phone-numbers) |
| Display name | Required when registering the number. Meta reviews it automatically when the account reaches a higher messaging limit. | [Display names](https://developers.facebook.com/documentation/business-messaging/whatsapp/display-names) |
| Messaging limit | New accounts reach 250 different people per 24 hours. Business verification is one of three ways to 2,000, and still depends on a quality check. | [Messaging limits](https://developers.facebook.com/documentation/business-messaging/whatsapp/messaging-limits) |

**Eligibility gate.** [Wati](https://support.wati.io/en/articles/11463212-how-whatsapp-messaging-limits-work-and-how-to-increase-them) (third party) says an account can only use authentication templates after completing a scaling path **and** reaching the 2,000 limit. A [Vonage article](https://api.support.vonage.com/hc/en-us/articles/30129084631068-Guidelines-and-Eligibility-Criteria-for-Creating-a-WhatsApp-Authentication-Template) (third party, seen only as a search summary) also requires business verification. The Meta pages read do not state this rule: **UNCONFIRMED officially**. Plan as if it were true.

### How long onboarding takes

| Step | Time | Source |
|---|---|---|
| Business verification, direct | 10 minutes to 14 business days | [360dialog](https://360dialog.com/blog/how-to-get-whatsapp-green-tick-verification/) (third party). Meta's own help page did not load: **UNCONFIRMED officially** |
| Business verification through an approved partner | minutes instead of days | [Meta](https://developers.facebook.com/documentation/business-messaging/whatsapp/solution-providers/partner-led-business-verification) |
| Template approval | up to 24 hours | [Meta](https://developers.facebook.com/documentation/business-messaging/whatsapp/templates/template-review) |
| Increase to the 2,000 limit; display name review | no time published | **UNCONFIRMED** |

Planning figure (my estimate, not a vendor commitment): reserve 3 to 4 weeks, to absorb one rejection.

### Effects on our design

- Meta error `131026` means the message could not be delivered, for example because the number is not on WhatsApp. ([Error codes](https://developers.facebook.com/documentation/business-messaging/whatsapp/support/error-codes)) An accepted request is therefore not a delivery. The "gateway fails" case of criterion 8 should also consider the delivery-status webhook, or rely on the user pressing "receive by SMS".
- Set the message time limit at or below the code's 10 minutes, as Meta advises. ([Time-to-live](https://developers.facebook.com/documentation/business-messaging/whatsapp/templates/time-to-live))
- Meta warns that the WhatsApp account and the phone number may belong to different people. This supports the decision not to use the phone for recovery. ([Best practices](https://developers.facebook.com/documentation/business-messaging/whatsapp/templates/authentication-templates/authentication-best-practices))

## 2. SMS to Brazil

| Provider | Price per SMS | Fixed cost | Sender | Delivery report (DLR) |
|---|---|---|---|---|
| **AWS End User Messaging** | [US$ 0.03](https://aws.amazon.com/end-user-messaging/pricing/) (R$ 0.17), all networks (price CSV on that page) | none found; optional short code US$ 330 setup + US$ 330/month | [No sender ID or long code; short codes only](https://docs.aws.amazon.com/sms-voice/latest/userguide/phone-numbers-sms-by-country.html) | [Yes](https://docs.aws.amazon.com/sms-voice/latest/userguide/configuration-sets-event-types.html), but in some countries "delivered" may only mean accepted by the carrier |
| **Infobip** | [US$ 0.02931](https://www.infobip.com/sms/pricing) (R$ 0.17), average across networks | UNCONFIRMED | [Name of up to 11 uppercase characters](https://www.infobip.com/docs/essentials/latam-registration/brazil-letter-of-authorization-loa-guidelines), Brazilian company and signed letter; unregistered names become a short code | Brazil behaviour UNCONFIRMED |
| **Zenvia** | [R$ 0.10 to 0.07](https://zenvia.com/zoe/) on the R$ 100 to R$ 2,000 packages | monthly package; [R$ 100 is the smallest](https://tudoprawhats.com.br/zenvia-o-que-e) (third party) | UNCONFIRMED | [Yes: SENT, DELIVERED, NOT_DELIVERED, REJECTED](https://zenvia.github.io/) (search summary; page did not load) |
| **Twilio** | [US$ 0.0599](https://www.twilio.com/en-us/sms/pricing/br) (R$ 0.34) per segment | number rental not checked | [Pre-registered name on TIM, Claro and Vivo, about 10 weeks; short code 2 to 4 weeks](https://www.twilio.com/en-us/guidelines/br/sms) | Yes; [Oi does not support it](https://www.twilio.com/en-us/guidelines/br/sms) |

- The Zenvia unit prices also appear in its [price PDF](https://www.zenvia.com/materiais/docs/custos-por-pais.pdf), which has no visible date. Its [English page](https://zenvia.com/en/prices/) shows different package volumes. Ask for a written quote.
- **Message text: no accents, at most 140 characters.** Some carriers replace accents or do not support Unicode, and one limits segments to 140 characters. ([Twilio guidelines](https://www.twilio.com/en-us/guidelines/br/sms))
- **AWS starts in a sandbox:** 10 verified numbers and US$ 1 per month. The first answer to a production request comes within 24 hours. ([AWS sandbox](https://docs.aws.amazon.com/sms-voice/latest/userguide/sandbox.html))
- **AWS has a monthly spending quota** and stops sending above it. ([AWS spending quota](https://docs.aws.amazon.com/sms-voice/latest/userguide/awssupport-spend-threshold.html)) It is a second barrier, not a replacement for the daily ceiling in criterion 17.
- **AWS risk:** each country is served through a single carrier partner, which AWS itself calls a single point of failure. ([AWS countries](https://docs.aws.amazon.com/sms-voice/latest/userguide/phone-numbers-sms-by-country.html))
- The proposed ceiling of R$ 20 per day covers about 117 SMS on AWS, or 571 WhatsApp messages.

## 3. WhatsApp with SMS fallback in one API

| Option | Fallback | Price | Limits |
|---|---|---|---|
| **Twilio Verify** | Automatic, but [a pilot with limited availability, through sales](https://www.twilio.com/docs/verify/whatsapp). Otherwise our code asks for SMS; the code stays the same. | [US$ 0.05 per successful verification](https://www.twilio.com/en-us/verify/pricing) plus the channel fee | Needs our own WhatsApp sender since 2024-03-01, so **the Meta process is not avoided**. No custom templates. |
| **Infobip** | [`smsFailover`](https://www.infobip.com/docs/whatsapp/message-types-and-templates/message-templates) option when sending a WhatsApp template | SMS as in section 2; WhatsApp fee UNCONFIRMED (page blocked) | We still generate and check the code. Trigger conditions UNCONFIRMED. |
| **Zenvia** | No native fallback found | - | UNCONFIRMED |

- The Twilio Verify estimate uses US$ 0.05 + US$ 0.0068 (WhatsApp) + 0.3 x US$ 0.0599 (SMS). Twilio's page shows two different WhatsApp fees for the US and none for Brazil, so the Brazil channel fee is **UNCONFIRMED**.
- **Recommendation: do the fallback in our code.** `PhoneCodeGateway` already has both paths, and criterion 8 already lets the user ask for SMS.

## 4. Transactional e-mail

| Provider | Price at about 5,000/month | Notes |
|---|---|---|
| **Amazon SES** | [US$ 0.80](https://aws.amazon.com/ses/pricing/) (R$ 4.54) on Essentials; US$ 0.50 (R$ 2.84) à la carte | New accounts start on Essentials and can switch. US$ 0.12 per GB of attachments. [São Paulo API and SMTP endpoints](https://docs.aws.amazon.com/general/latest/gr/ses.html). |
| **Postmark** | [US$ 15](https://postmarkapp.com/pricing) (R$ 85.14), includes 10,000 | Free plan has only 100 per month. |
| **Resend** | [US$ 20](https://resend.com/pricing) (R$ 113.52), includes 50,000 | Free plan has 3,000 per month, at most 100 per day. |

SES starts in a sandbox: only verified recipients, 200 e-mails per day. AWS gives a first answer within 96 hours. ([SES production access](https://docs.aws.amazon.com/ses/latest/dg/request-production-access.html))

**Deliverability requirements**

| Rule | Gmail, any volume | Gmail, more than 5,000/day to Gmail | Outlook.com, about 5,000/day or more |
|---|---|---|---|
| SPF and DKIM | at least one | both | both |
| DMARC | recommended | required, `p=none` accepted | required, `p=none` accepted |
| TLS and reverse DNS | required | required | not checked |
| Spam rate | below 0.3% | below 0.3% | not checked |

Sources: [Google sender guidelines](https://support.google.com/a/answer/81126); [Microsoft support](https://support.microsoft.com/en-us/outlook/fix-ndr-error-550-5-7-515-in-outlook-com) (read through a search summary that also used third-party guides).

**Do from the first day, at any volume:** SPF, DKIM aligned with the sender domain, and DMARC at `p=none` with reports, tightened later. This depends on choosing the production domain. Google's one-click unsubscribe rule names only marketing and subscribed messages, so verification codes appear to be outside it.

## 5. Alphanumeric CNPJ

**Validation must accept both formats.** The Receita Federal says both are valid and that public and private systems must handle both. ([RFB questions and answers](https://www.gov.br/receitafederal/pt-br/centrais-de-conteudo/publicacoes/perguntas-e-respostas/cnpj/cnpj-alfanumerico.pdf), items 7, 11 and 20)

| Fact | Detail | Source |
|---|---|---|
| Legal basis | IN RFB 2.229, of 2024-10-15 | [RFB news](https://www.gov.br/receitafederal/pt-br/assuntos/noticias/2024/outubro/cnpj-tera-letras-e-numeros-a-partir-de-julho-de-2026) |
| In use since | 2026-07-31; the first was `00.000.000/E08G-12` | [RFB news](https://www.gov.br/receitafederal/pt-br/assuntos/noticias/2026/julho/receita-federal-gera-o-primeiro-cnpj-em-formato-alfanumerico) |
| Existing numbers | do not change; new all-digit numbers may still be issued | same |
| Format | 14 characters: 12 of `A-Z` or `0-9`, then 2 check digits, always numeric. Mask `XX.XXX.XXX/XXXX-DV` | RFB questions and answers, items 2 and 21 |
| Mixed numbers | an all-digit company can get a branch with letters, such as `12.345.678/000A-08` | RFB questions and answers, items 17 and 23 |

**Check digits** ([Serpro](https://www.serpro.gov.br/menu/noticias/videos/calculodvcnpjalfanaumerico.pdf))

1. Value of each character = ASCII code minus 48 (`0` to `9` keep their value, `A` = 17, `Z` = 42).
2. First digit: multiply the 12 values by `5 4 3 2 9 8 7 6 5 4 3 2` and add them up. Take the remainder of the division by 11. If it is 0 or 1 the digit is 0; otherwise it is 11 minus the remainder.
3. Second digit: add the first digit to the end and repeat with `6 5 4 3 2 9 8 7 6 5 4 3 2`.

The same routine covers both formats. I ran it against these valid numbers, which can be used as test cases: `12ABC34501DE35`, `00000000E08G12`, `12345678000A08` and `62658737000153` (COFECI, all digits).

**For our code:** store as text, never as a number; remove the mask and convert to upper case before validating and before the uniqueness check (criterion 41); do not show a numeric-only keyboard. The regular expression is `^[A-Z0-9]{12}[0-9]{2}$`. Repeated-digit numbers such as `00000000000000` pass the arithmetic and need their own refusal.

## 6. CRECI

### Registration types

| Type | Identification | Source |
|---|---|---|
| Main, individual (*principal, pessoa física*) | no letter defined in the text read; the `F` commonly seen is UNCONFIRMED | [Resolution 327/92](https://intranet.cofeci.gov.br/arquivos/legislacao/resolucao_327_1992.pdf), arts. 4, 5 and 8 |
| Main, company (*pessoa jurídica*) | number preceded by `J` | same, art. 24 onwards |
| Secondary (*secundária*), individuals only | number followed by `S`; for regular work in another region | same, arts. 6 and 30 onwards |
| Intern (*estagiário*) | number preceded by `E-`, for example `E-123` | [Resolution 1.127/09](https://intranet.cofeci.gov.br/arquivos/legislacao/resolucao_1127_09a.pdf), art. 7 |

- *Exercício eventual* is a temporary authorization in another region, not a registration type. Since Resolution 1.582, published on 2026-12-10, it lasts 4 months. ([Atlas Público](https://atlaspublico.com.br/noticias/cofeci-dispensa-anuidade-de-inscricao-secundaria-e-amplia-109805), third party; the official text was not found at COFECI.)
- **An intern may not advertise or broker in their own name.** (Resolution 1.127/09, art. 8) So an intern's CRECI should not satisfy "CRECI" as a requirement to publish (criterion 48).

### Status

| Status | Basis |
|---|---|
| Suspenso | Resolution 327/92, art. 43: at the person's request, by court order, or as a penalty |
| Cancelado | Resolution 327/92, art. 47: on request, on death or closure, or as a penalty. Cancellation for unpaid fees is reversed once the debt is paid (§ 2) |
| Ativo | the normal state; the text read does not define it as a label |

- Suspending or cancelling the main registration does the same to the secondary one. (Resolution 327/92, art. 7)
- The exact labels shown by CRECI-GO are **UNCONFIRMED**: the lookup has an anti-robot check, and I did not query a real person.

**Answer to Q12:** keep the status list Ativo, Suspenso, Cancelado. Change the type list to **Pessoa física, Pessoa jurídica, Secundária, Estagiário**. Store the state next to the number, and accept letters in the number.

### Public lookup

- **CRECI-GO has a public page:** [broker search](https://www.crecigo.conselho.net.br/form_pesquisa_cadastro_geral_site.php), by registration number, CPF/CNPJ or name and other fields. It uses Cloudflare Turnstile, so it is meant for people, not for our server.
- **CRECI-GO also issues and validates** a [certificate of good standing](https://www.crecigo.conselho.net.br/form_emite_certidao_regularidade.php), by registration number and person type. The Phase 9 team can use it when checking a broker by hand.
- **No official API was found**, from COFECI or CRECI-GO. Whether COFECI has a national public search is UNCONFIRMED; sources disagree.
- Unofficial APIs exist, such as [Busca CRECI](https://github.com/19950512/buscacreci) and [IMOBISEC](https://imobisec.com.br/) (third parties). Not recommended without checking their legal basis: they republish personal data.

This matches the plan: self-declared CRECI in Phase 1 and human review in Phase 9.

## Still unconfirmed

1. Meta's official text on who can create authentication templates, and on business verification time.
2. Meta's BRL rates for 2027-01-01.
3. Infobip: minimum commitment and WhatsApp fee. Zenvia: sender rules and a current quote.
4. Twilio Verify's WhatsApp channel fee for Brazil.
5. The status labels CRECI-GO displays, and the official text of Resolution 1.582.
6. Real SMS delivery rate per carrier, for every provider.
7. LGPD terms for the foreign providers (data processing agreement, international transfer). Not part of this task, but needed before hiring.
