# Sign-up (`/cadastro`)

Uses `access-shared.md`. Criteria 1, 2, 7, 10, 12 to 15.

## Purpose

Collect the minimum to create a login. Everything else comes later, in the profile.

## Content

- `h1`: "Fazer cadastro"
- Text: "Depois desta etapa, vamos confirmar seu e-mail e seu celular."

| Field | Label | Attributes | Error |
|---|---|---|---|
| `name` | "Nome completo" | `autocomplete="name"` | "Informe seu nome." |
| `email` | "E-mail" | `type="email"`, `autocomplete="email"`, no autocapitalize | "Informe um e-mail válido, como nome@exemplo.com." |
| `phone` | "Celular com DDD" | `PhoneField`; help: "Use um número com WhatsApp. O código chega por lá." | "Informe um celular do Brasil com DDD." |
| `password` | "Senha" | `PasswordField`, `autocomplete="new-password"` | below |
| `terms` | "Li e aceito os Termos de uso e a Política de privacidade." | checkbox, starts unchecked | "Para continuar, aceite os termos." |

- Password rules, live, and their errors: `access-shared.md`.
- Disposable e-mail (422): "Não aceitamos e-mails temporários. Use outro endereço."
- The links go to `/termos/{versão}` and `/privacidade/{versão}` of the version read, the one the person accepts, and to `/termos` and `/privacidade` until it is read (`legal-pages.md`). They open in a new tab, so the form is not lost; each accessible name ends with "(abre em nova aba)". They are separate from the checkbox label's click area: tapping a link does not tick the box.
- Button: "Continuar" / "Enviando…"
- Below: "Já tem cadastro? **Entrar**" → `/entrar`.

There is no "confirm password" field: "Mostrar senha" does that job.

## Closed (`SIGN_UP_OPEN=false`)

| Invitation open in this browser | Page |
|---|---|
| no | `h1` "O cadastro está fechado no momento", "O Imobflix é um sistema para corretores de imóveis cuidarem de clientes, negócios e finanças. Por enquanto, só se cadastra quem recebe um convite de quem já usa." †, "Recebeu um convite? Abra o link do e-mail neste navegador." †, then "Já tem cadastro?" and the button "Entrar", and "Dúvidas? Escreva para {suporte}." † when there is an e-mail. No form. With a sign-up in progress, its `Alert` stays below the text |
| yes | the form, with "Use o e-mail que recebeu o convite." as the help of "E-mail" |

- While the answers are awaited: skeleton, so the form never shows and then leaves. If they fail, or take more than 5 seconds: the form, without the help, and they are not asked again; the server refuses by itself.
- 403 `sign_up_closed` on sending: form alert with the message of the server, and what was typed stays. It says nothing about the e-mail having a login.

## Layout

Access layout, one column at every width. The checkbox row is at least 44 px tall.

## States

- **Loading:** skeleton while the page asks whether sign-up is open. Then "Continuar" waits for the version of the terms in force (`GET /api/terms`).
- **The version could not be read:** under the links of the terms, "Não foi possível conferir a versão dos termos. O que você digitou continua aqui." with "Tentar novamente" / "Tentando…". Nothing is sent. After trying again, focus goes to the checkbox of the terms only if this site has the version read; otherwise, to the notice.
- **The version:** under the links, the one in force by the API, also when a newer one is already published.
- **Another version started with the page open:** the box is unticked, with "Os termos mudaram. Leia de novo e aceite. O que você digitou continua aqui." †, and the focus on it after a refusal. The next sending carries the new version, only after a new tick.
- **The box was ticked before the version was read:** with a single version in this site, the tick holds. With more, nobody knows which text was opened: the box is unticked, with "Só agora foi possível conferir a versão dos termos. Leia esta versão e aceite. O que você digitou continua aqui." † and, after "Tentar novamente" or a sending, the focus on it. Nothing is sent before a new tick.
- **This site does not have the version in force:** "Os termos mudaram. Recarregue a página, leia de novo e aceite. Você vai precisar preencher de novo." Nothing is sent, and no draft or password is kept for the reload.
- **Success:** goes to `/cadastro/verificacao` (whoever already left the page stays where they are: signing in with that e-mail and password leads there, and so does the notice of a verification in progress on the way back), with the same status, body and next screen for a new or an already used e-mail or phone.
- **422 / 429:** shared patterns. **A lost answer:** "Não deu para confirmar se o cadastro foi enviado. Toque de novo em Continuar; se chegar mais de um código, use os últimos." †, and without any answer "Verifique sua conexão e toque…". The 429 text is the same whether the limit is by IP, e-mail or phone.
- **Verification already in progress in this browser:** `Alert` at the top: "Você tem um cadastro em andamento." with the link "Continuar de onde parei" → `/cadastro/verificacao`. The form stays usable to start again.
- **Already signed in:** redirect to `/`.

## Keyboard and screen readers

Tab order: brand → fields in order ("Mostrar senha" after the password) → checkbox → terms links → "Continuar" → "Entrar". The password rules are linked to the input by `aria-describedby`.
