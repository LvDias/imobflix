# Check of the CRECI, for the broker (`/configuracoes/perfil?etapa=creci`)

**Approved to build switched off, by the Maestro, 2026-12-27.** Turning it on for real brokers waits for "What holds turning it on" of `../creci-review.md`. Uses `broker-profile.md` and `access-shared.md`. Criteria 1 to 12, 27 and 36 of `../creci-review.md`. API: `creci_check` of `GET /api/profile`, `POST /api/profile/creci-check-requests`. Every text is new and waits for review †. Examples use invented people.

## Purpose

Ask for the check, know how it is, and see when the card was opened.

## Place

A `Card` in the step "CRECI", above the form, `h3` "Conferência do CRECI". With `creci_check` null (switch off, or no account of the person in the list) nothing of this file exists, and the step is as today.

It is about what is **saved**. With something typed and not saved, the button gives its place to "Salve esta etapa para pedir a conferência."

## What it shows

| `state` | Icon and title | Text | Action |
|---|---|---|---|
| `not_asked`, something missing | `Circle` "CRECI ainda não conferido" | "Falta para pedir:" and the links of the table below | none |
| `not_asked`, complete | `Circle` "CRECI ainda não conferido" | "Nossa equipe compara o seu perfil e a foto da carteira com a consulta do conselho do seu estado." | "Pedir conferência" |
| `waiting` | `Clock` "Conferência pedida em 26/12/2026" | "Você recebe um e-mail quando terminar. Pode continuar usando o sistema." and "Se você mudar o nome, o CPF ou CNPJ, o CRECI ou a foto da carteira, o pedido sai da fila." | none |
| `request_changed` | `TriangleAlert` "O pedido saiu da fila" | "Você mudou os dados ou a foto depois de pedir." | "Pedir de novo" |
| `checked` | `CircleCheck` "CRECI conferido em 26/12/2026" | "A equipe do Imobflix comparou os seus dados com a consulta do conselho nesse dia. Não substitui a certidão do conselho." and, with a card saved, "A foto da carteira não é mais necessária. Você pode remover." | "Remover a foto" |
| `data_changed` | `TriangleAlert` "A conferência não vale mais" | "Você mudou os dados que conferimos em 26/12/2026. O que depende da conferência está fora do ar. Se foi engano, volte aos dados de antes e a conferência volta a valer." | "Pedir de novo" |
| `refused` | `CircleX` "Não conseguimos conferir" | the reason of the spec, in one sentence, and "Corrija e peça de novo. Se achar que erramos, fale com o suporte." For any reason but the photo that cannot be read, also: "O que depende da conferência, como o seu site, fica fora do ar até uma nova." "Como o seu site" only for who may have one | "Pedir de novo" |
| `suspended` | `CircleX` "Conferência suspensa em 26/12/2026" | the reason, and "O que depende dela, como o seu site, fica fora do ar até uma nova conferência aprovada. O resto do sistema continua igual. Se achar que erramos, fale com o suporte." "Como o seu site" only for who may have one | "Pedir de novo" |

- "Pedir de novo" follows the rule of what is missing, too.
- `waiting`, `request_changed`, and `refused` for a photo that cannot be read, with `is_barred`: also "O que depende da conferência, como o seu site, está fora do ar até uma nova conferência aprovada." "Como o seu site" only for who may have one. A new request does not bring back what a suspension took down.
- Icon and word always together. `text-success`, `text-warning` and `text-destructive` only in the icon.
- `checked`, with the situation of the profile "Suspenso" or "Cancelado": under the text, "No seu perfil a situação está como {situação}, então nada é publicado."

**What may be missing,** each a link to its field: "Nome completo", "Nome profissional", "CPF ou CNPJ" (step Identificação), "Número do CRECI", "Estado (UF)", "Tipo", "Situação", "Foto da carteira". "Estagiário" has no links: "O CRECI de estagiário não permite anunciar em nome próprio, então não é conferido." With "Suspenso" or "Cancelado": "Só conferimos um CRECI ativo.", under the links.

With something typed and not saved, the sentence "Salve esta etapa para pedir a conferência." also shows under the links: they are about what is saved.

While the photo of the card is being sent or removed, the button gives its place to "Espere a foto da carteira terminar de salvar para pedir." A request with the old photo would leave the queue as soon as the new one is saved.

## Asking

"Pedir conferência" opens a `ConfirmDialog`, because it lets other people see a document:

- Title: "Pedir a conferência do CRECI?"
- "Uma pessoa da nossa equipe vai abrir a foto da sua carteira e comparar nome, número, estado, tipo e situação com a consulta do conselho. Ela também vê a foto do seu perfil e parte do seu CPF ou CNPJ. Cada abertura da foto da carteira fica registrada, e você vê a data aqui." **[confirmar]**
- "Cancelar", "Pedir conferência". Sending: "Pedindo…".
- Until the answer, also for who leaves the step and comes back, the photo of the card and the button wait, and so does saving Identificação and CRECI: "Esperando o pedido…". A change saved meanwhile would take the request out of the queue without the question below.
- Done: toast "Pedido enviado.", and the focus goes to the title of the card.

| Answer | Text |
|---|---|
| 422 | the link of what is missing, with the focus on it |
| 409 `conflict` | shared copy, "Recarregar" |
| 409 `refused` | the profile is read again, and the card shows how it is |
| 409 `refused`, the text of the question changed since the page was loaded | "O texto deste pedido mudou. Atualize a página e leia de novo antes de pedir." † Without "Recarregar", which reads the profile again and would leave the old text |
| 429 | "Você já pediu várias vezes hoje. Tente de novo amanhã." |
| No answer, 5xx | "Não deu para confirmar se o pedido foi enviado. Confira aqui antes de repetir." and the profile is read again. Without any answer, as in the other forms, "Verifique sua conexão e confira aqui antes de repetir." |

The two versions sent are the ones of when the step was opened, so what was saved in another place since is a `conflict` and not a surprise. The text of a failure leaves the card when the state changes: the new state is the answer.

Who left the step before the answer hears of a failure in a notice that stays: "O pedido de conferência do CRECI não foi enviado. Para tentar de novo, abra Perfil, etapa CRECI." with the reason between the two, or "Não deu para confirmar se o pedido de conferência do CRECI foi enviado. Confira em Perfil, etapa CRECI, antes de repetir."

## Before losing the check

While `waiting` or `checked`, saving Identificação or CRECI with one of the six data changed asks first. Replacing or removing the photo asks only while `waiting`.

- `checked`: "Mudar os dados conferidos?", "A conferência de 26/12/2026 deixa de valer agora, e o que depende dela sai do ar até uma nova.", "Continuar editando", "Mudar e salvar".
- `waiting`: "Mudar os dados do pedido?", "O pedido sai da fila, e você precisa pedir de novo.", the same buttons.

The photo asks after it is chosen and found good to send, so that a wrong file costs no question.

## History

`Fold` "Histórico da conferência", closed, only with something in it. A `ul`, the newest first, up to 20: date and hour, and "Você pediu a conferência", "A equipe do Imobflix abriu a foto da sua carteira", "Conferido", "Não conferido: {motivo}", "Conferência suspensa: {motivo}". CRECI number and state of that day beside each one. Never the name of who did it. Closed, the line says how many: "3 registros".

## Changes in `broker-profile.md`

| Where | Today | With the block |
|---|---|---|
| Help of "Situação" | "Informado por você. Ainda não conferimos com o CRECI." | "Informado por você." The card says the rest |
| "Foto da carteira", why we ask | "Comprova o CRECI informado. Não aparece para o público." | "Comprova o CRECI informado. Nossa equipe só abre quando você pede a conferência. Não aparece para o público." **[confirmar]**, needs the owner's approval |
| "Foto da carteira", help | the one of `PhotoField` | and "Só a frente. O verso pode ter CPF, RG e o nome dos seus pais." For "Pessoa jurídica": "Envie o certificado de inscrição da empresa." **[confirmar]** |
| Summary "Seu perfil está completo." | | and, while not `checked`, "Falta a conferência do CRECI." with the link "Ver" |

## E-mail

Subject: "A conferência do seu CRECI terminou". Text: "Abra o Imobflix para ver o resultado." with the link to this step, and the line of the other notices about the support. The same for the three results. No number, name nor reason.

## Layout

One column. 360 px: icon and title in one line that wraps, text, button in full width. From `lg`, the button on the right of the title.

## States

Loading, error and 409 are the ones of the step. The card is never drawn before the answer, so it does not jump from "não conferido" to "conferido".

## Keyboard and screen readers

- Order: card, then form. The links of what is missing open the step and focus the field.
- The title of the card is announced politely when the state changes.
- "Pedir conferência" and its dialog follow `ConfirmDialog`: focus on "Cancelar", Esc closes.

## Not included

A term for the answer, the place in the queue, a conversation with the team, and any mark on a public page.
