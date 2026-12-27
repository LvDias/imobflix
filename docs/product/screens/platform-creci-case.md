# Area of our team: one check (`/equipe/creci/{id}`)

**Approved to build switched off, by the Maestro, 2026-12-27.** Turning it on for real brokers waits for "What holds turning it on" of `../creci-review.md`. Uses `platform-entry.md`. Criteria 19 to 31 of `../creci-review.md`. API: `GET /api/platform/creci-checks/{user_id}`, `GET …/photo`, `POST …/card-views`, `…/approval`, `…/refusal`, `…/suspension`. Every text is new and waits for review †. Examples use invented people.

## Purpose

Compare three things, the profile, the card and the page of the council, and decide with a reason that the broker will read.

## Page

1. "← CRECI", back to the list the person came from.
2. `h1` with the full name. Under it, how it is: "Pediu em 26/12/2026 14:05", "Conferido em …, conferir de novo em …", "Recusado em …", "Suspenso em …".
3. **Signs,** `Alert` with `TriangleAlert`, only when there are: "Outra pessoa já foi conferida com este número. Pode ser normal em uma empresa. Em uma pessoa, confira com mais cuidado.", "Já recusamos ou suspendemos esta pessoa antes. Veja o histórico." and "Outro login com este CPF ou CNPJ já foi recusado ou suspenso. Pode ser de outra pessoa."
4. `h2` **"1. Dados do perfil"**, a `dl`: "Nome completo", "Nome profissional", "Número do CRECI" (with "Copiar"), "Estado (UF)", "Tipo", "CPF" or "CNPJ" masked, "•••.•••.•••-12", and the profile photo, 160 px, asked for with `…/photo` and kept only in memory. Without one: "Sem foto de perfil". When it does not open: "A foto do perfil não abriu.", or on a 429 the sentence of the card, and "Tentar novamente". No "Mostrar".
5. `h2` **"2. Carteira"**, only in a waiting request.
6. `h2` **"3. Conselho"**.
7. `h2` **"4. Decisão"**.
8. `h2` "Histórico": as the broker reads it, and here with **who** of the team did each thing.

When checking again, or in a case found by the search, "Carteira" does not exist and the numbers follow.

### Carteira

- Closed: "A foto só aparece quando você abrir. A abertura fica registrada, e {nome} vê a data." Button "Abrir a foto da carteira". Loading: "Abrindo…".
- Open: the photo, at most as wide as the page, with "Ampliar" (in a `Dialog`, scrolling both ways) and "Fechar a foto". `alt`: "Carteira enviada por {nome}". From `lg`, beside the data of the profile, to compare without scrolling.
- It is an image in memory, out of the cache of the readings: closing it, leaving, going to another page of the area or losing the entry drops it, and opening again is another record. The same goes for the profile photo, without the record. Neither goes to a printed page.
- Failure after the record (502): "A foto não abriu, e a tentativa ficou registrada. Tente de novo." No answer, or another 5xx: "A foto não abriu, e a tentativa pode ter ficado registrada. Verifique sua conexão e tente de novo." 409: the sentence and the button of the decision, below. 429: "Muitas fotos abertas em pouco tempo. Tente de novo em {N} minutos."
- An image that cannot be read (422 on `card`): "Esta foto não abre. Você pode recusar com 'Não conseguimos ler a foto da carteira'."

### Conselho

- "Procure pelo número na consulta do conselho e compare nome, tipo e situação."
- Link, new tab, `rel="noopener noreferrer"`: **"Abrir a consulta do CRECI-GO"**. Only the page, never with the number in the address. For GO, also "Abrir a certidão de regularidade".
- The addresses are a constant, with the day somebody of ours confirmed each one. Today: GO and SP, read on 2026-12-26. State without one: "Ainda não temos o endereço da consulta do CRECI-{UF}. Entre pelo site oficial do conselho, nunca por um link enviado pelo corretor."
- "Se a página do conselho pedir para provar que você é uma pessoa, responda lá. O {brand} não consulta o conselho por você."
- "Não copie para cá nada além do que a decisão pede."

### Decisão

Three buttons, by the state: "Aprovar" (main) and "Recusar" for a waiting request; "Aprovar de novo" and "Suspender" (destructive) for who is checked. **"Suspender" is also there for who was approved before and has changed data or a new request waiting:** changing the profile does not avoid it. Without any of them: a case refused and never approved, or already suspended, "O corretor precisa pedir de novo." With changed data, above "Suspender": "Os dados mudaram depois da conferência. O que depende dela já está fora do ar, e volta se ele desfizer a mudança. Suspenda se isso não pode acontecer."

**Aprovar,** a `FormSheet`:

- "Onde você conferiu?", radios: "Consulta no site do conselho", "Certidão de regularidade", "Contato com o conselho".
- "Confirme o que você viu", four boxes, none ticked:
  - "O número, o estado e o tipo são os mesmos."
  - "O nome é o mesmo do perfil."
  - "O conselho mostra a inscrição como ativa." **[confirmar]** the words of each council
  - "A foto e o nome da carteira são da pessoa do perfil." Not when checking again.
- "Vamos conferir de novo em {data}."
- "Aprovar conferência". With no photo of the card shown on this page yet, also when this person opened it before: in place of the form, "Abra a foto da carteira antes de aprovar."

**Recusar** and **Suspender,** a `FormSheet`:

- "Motivo", radios with the texts of the spec, complete, as the broker will read them.
- "Outro motivo" opens "Explique para o corretor", 10 to 300 characters. Help: "O corretor vai ler exatamente este texto. Não escreva dados de outras pessoas." The browser does not keep it to suggest later.
- "Recusar pedido", with "Se o motivo não for a foto da carteira, o que depende da conferência, como o site, também sai do ar." †, or "Suspender conferência" with "O que depende dela, como o site, sai do ar agora. O corretor continua usando o sistema."
- Both show, before sending: "{nome} recebe um e-mail e lê o motivo no perfil."

After any of them: toast "Conferência aprovada.", "Pedido recusado." or "Conferência suspensa.", and back to the list, with the focus on the next row, or on the title when it was the last.

## States

| State | What appears |
|---|---|
| 429 | on opening a case: "Muitos pedidos abertos em pouco tempo. Tente de novo em {N} minutos." In the sheet: "Muitas decisões em pouco tempo. Tente de novo em {N} minutos.", and what was written stays |
| Loading | skeleton of title and data, `aria-busy` |
| 404 | "Este pedido não existe mais.", "Voltar para a lista" |
| Own request | the data, without card and without decision: "É o seu CRECI. Outra pessoa da equipe precisa conferir." |
| 409 in "Aprovar" and "Recusar": decided by another person, the data changed, or another person was checked with this number since the page was read. "Suspender" never has it | in the sheet, what was written stays: "Este pedido mudou enquanto você conferia. Recarregue para ver como está." and "Recarregar" |
| 422 | on the field; without a field, on top of the sheet |
| No answer, 5xx | "Não deu para confirmar se a decisão foi salva. Recarregue antes de repetir." and "Recarregar". Until then no sheet of this case sends, also after closing and opening it |
| "Recarregar" | closes the sheet and reads the case again. The reason and the message come back when the same sheet is opened; the four confirmations do not |
| Entry ended | `platform-entry.md` |

## Layout

360 px: one column, in the order above. From `lg`: data and card side by side, council and decision below. The sheets are the ones of `FormSheet`, and closing with something filled asks before discarding.

## Keyboard and screen readers

- Order of focus is the visual one of 360 px. The whole line of each box is the target.
- Opening the photo moves the focus to it; closing gives it back to the button.
- "Copiar" announces "Copiado", as everywhere.
- The signs are read right after the title, not as an interruption.

## Not included

Showing the full CPF; an internal note; a print of the page of the council; undoing a decision; deciding many at once; writing to the broker outside a decision; suspending the account.
