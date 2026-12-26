# Rule of the agency (T4a): deadline, new acceptance, what I accepted

Criteria 15 to 19 of `../accounts-and-team.md`. Only in an agency; an individual account does not change, and asks for nothing new in Membros. The words of each version live in `frontend/features/workspace/components/agency-rule-text.tsx`. **[confirmar]** the whole text with the lawyers before agencies are turned on.

`{prazo}` always has its unit: "90 dias", "1 dia".

## Shared: the text of the rule

One component takes `text_version` and `hold_days` and renders the text of that version. It is used in `/convite`, in the sheet of Membros and in "Regras que aceitei". Everything open, no accordion, no scroll area of its own. Headings: `h2` in `/convite`, `h3` inside a sheet, whose title is the `h2`.

The answer always carries the version of the text the page drew, a constant of the frontend, never the number that came from the API.

A published version is never edited: someone may have accepted it. Changing any word adds a version.

**Unknown version** (page opened before a deploy): instead of the text, "Recarregue a página para ler esta versão da regra." and the button "Recarregar". Without the text on the screen there is no checkbox and no accept button.

## 1. Section "Regra da imobiliária" in Membros

A compact `Card`, `h2`, **first on the page**, above "Pessoas na conta": with 20 people on the list, a broker would never reach it below.

| Who | Content | Actions |
|---|---|---|
| Titular | "Quem entra na imobiliária aceita esta regra. Ela diz com quem ficam os clientes se a pessoa sair." and "Prazo dos negócios retidos: **{prazo}**" | "Alterar prazo" (`outline`), "Ler a regra" (text button, underlined) |
| Corretor, Administrador, up to date | "Você aceitou em {data}, com prazo de {prazo} para os negócios retidos." | "Ler a regra", link "Regras que aceitei" |
| Same, **deadline changed** | "Você aceitou **{prazo aceito}**. O prazo atual é de **{prazo novo}**." and "Enquanto você não aceitar o novo, vale o que você aceitou." | "Ler e aceitar" (`outline`), link "Regras que aceitei" |
| Same, **only the text changed** | "O texto da regra mudou. O prazo continua de {prazo}." and "Enquanto você não aceitar o novo texto, vale o que você aceitou." | the same |
| Same, **both changed** | "O texto da regra mudou. Você aceitou **{prazo aceito}**, e o prazo atual é de **{prazo novo}**." and "Enquanto você não aceitar a nova regra, vale o que você aceitou." | the same |
| `accepted` null and not Titular (should not happen) | "Você ainda não aceitou a regra desta imobiliária." | "Ler e aceitar" |

- **Nothing to do about it (the Titular with a deadline, the others up to date): one closed line**, "Prazo de {prazo}" † beside the title: what is read once a year must not push the people down every day. Opening it shows the content above. Without a deadline, for who has to know it, or with something to accept, it is open and cannot be closed. What was waiting stays open once it is done, until the page is left.
- Plain text, no warning color, no badge: nothing is blocked, and refusing is a valid choice. The primary button of the page stays "Convidar pessoa".
- **360 px:** text, then the buttons full width, stacked. **≥ md:** buttons side by side under the text.

### No deadline yet (`current` null)

- **Titular:** "Prazo dos negócios retidos: não definido" and "Enquanto não houver prazo, ninguém consegue aceitar um convite." Button "Definir prazo" (primary: it is what is missing). The field starts empty; do not suggest 90, which is provisional.
- **Administrador:** "O titular ainda não definiu o prazo dos negócios retidos. Enquanto isso, ninguém consegue aceitar um convite." No button.
- **Corretor:** only what they accepted, if anything; otherwise the section is not rendered.
- "Convidar pessoa" keeps working: the invitation lasts 7 days and is accepted once there is a deadline.

### States

Skeleton of one line while loading. Error: shared state in the card, "Não foi possível carregar a regra.", with retry; the lists of people do not depend on it.

## 2. Sheet of the deadline (Titular)

`FormSheet`, title "Alterar prazo" or "Definir prazo".

1. Field "Prazo dos negócios retidos, em dias", `inputmode="numeric"`, starts with the current value. Help: "De 1 a 180 dias corridos, a contar do dia da saída."
2. Below, always visible, in `text-sm`: "O novo prazo vale para quem entrar a partir de agora, inclusive com convite já enviado. Quem já participa continua com o prazo que aceitou, a menos que aceite o novo." When setting it for the first time, only: "Vale para quem entrar a partir de agora, inclusive com convite já enviado."
3. "Salvar" / "Salvando…" and "Cancelar".

- Error on the field: "Informe um número inteiro de 1 a 180."
- Success: toast "Prazo alterado para {prazo}." ("Prazo definido: {prazo}." the first time). When there are other people in the account, the toast adds: "Avise a equipe: cada pessoa vê o novo prazo em Membros."
- No confirmation dialog: the change can be undone and affects nobody who is already in.
- 403: shared copy. 409 (changed meanwhile): shared copy with "Recarregar", which reads the rule again and closes the sheet.

## 3. Sheet to read and accept

Title "Regra da imobiliária". The same sheet reads and accepts.

- **Reading:** the text of the version, then "Versão {n} da regra.", and "Fechar". For the Titular, `{prazo}` is the current one. For the others, "Ler a regra" shows **what they accepted**.
- **Accepting:** before the text, a `<dl>` with both numbers, even when equal:
  - "Você aceitou": "{prazo aceito}, em {data}"
  - "Regra atual": "{prazo novo}"
  - below it, "Enquanto você não aceitar, vale o que você aceitou."
  - then the new text and, last, the unticked checkbox and the version line of the invitation.
- Buttons "Aceitar regra" / "Aceitando…" and "Agora não". The checkbox scrolls with the text; only the buttons are fixed, so nobody ticks before the end of the text.
- Not ticked: error on the checkbox, which takes the focus, "Marque a caixa para aceitar a regra."
- **A tick holds only for the version and deadline it was given to.** If they change on the screen, for example when the person comes back to the window, the checkbox is unticked and the alert below appears; nothing is sent until they tick again.
- 422 on version or deadline: alert on top, focused, "A regra mudou. Leia de novo antes de aceitar."; new numbers, new text, checkbox unticked. 409: the rule is read again; if what the person accepted is already the current rule, it counts as accepted, otherwise the same alert.
- Success: toast "Você aceitou a nova regra, com prazo de {prazo}.", the sheet closes, focus on the `h2` of the section, whose button is gone.
- A new deadline does not say whether it is better or worse for the person. That is for them to judge.

### Notice outside Membros

**None now.** An acceptance that is optional, shown on Início until it is given, would push the person to accept, and "agora não" would need to be stored. The Titular is told to warn the team (section 2).

## 4. "Regras que aceitei" (`/configuracoes/seguranca/regras-aceitas`)

The address is fine: it opens without an active account, and that is what matters after leaving. **Title "Regras que aceitei"**, back link "← Segurança". Text: "As regras das imobiliárias em que você entrou, inclusive das que você deixou. Só você vê esta página."

`<ul>` in a `Card` with `divide-y`, newest first. Each `<li>`:

- `{conta}`, the name at the time of the acceptance, in `font-semibold`, up to 80 characters, `wrap-anywhere`
- "Prazo de {prazo} · Versão {n}" in `text-sm`
- "Aceita em 23/12/2026 14:05" in `text-sm text-muted-foreground`
- "Ler a regra" (text button, 44 px below md), accessible name "Ler a regra de {conta}, aceita em {data}". On the right from md.

It opens a `Sheet`: title "Regra aceita em {conta}", "Aceita em {data} · Versão {n}", the text of **that version with that deadline**, "Fechar". No checkbox.

Do not mark which one is in force: the API does not say whether the person is still in that agency.

- **Card on Segurança**, last, after "Atividade de segurança": `h2` "Regras que aceitei", "As regras das imobiliárias em que você entrou.", link "Ver regras". **Not rendered for who never accepted one**, nor while loading: most people work alone, and being last it moves nothing when it appears. If that read fails, render it, so that a failure never hides it.
- **Empty** (direct address): icon `ScrollText`, "Nenhuma regra aceita", "Quando você entrar em uma imobiliária, a regra que aceitar aparece aqui."
- **Loading:** 3 skeleton rows. **Error:** "Não foi possível carregar suas regras.", with retry. **Pagination:** shared, 20 per page; page past the end as in "Atividade de segurança".

## 5. Auditoria

Nothing new: `hold_days` and `rule_text_version` appear in `changes` as they come, like every other field. When the page gets labels for fields: "Prazo dos negócios retidos, em dias" and "Versão da regra".

## 6. Invitation (`/convite`)

- After the description of the role: the text, with four `h2` in `text-base` semibold and lists in `text-sm`; then the unticked checkbox "Li e aceito esta regra. O prazo dos negócios retidos é de {prazo}." and, in `text-sm text-muted-foreground`, "Versão {n} da regra. Você pode reler quando quiser, mesmo depois de sair."
- "Aceitar convite" stays on. Not ticked: error on the checkbox, which takes the focus, "Marque a caixa para aceitar o convite."
- 422 on version or deadline: the same alert as in section 3, with the new text and the checkbox unticked.
- "Agora não" stays at the end, below "Aceitar convite".
- Agency without a deadline: no text and no checkbox; accepting shows the message of the API.
- The rule shows only to the signed-in person with the right e-mail.

## Keyboard and screen readers

- Sheets: focus on the title when they open, because the content is to be read; back to the button that opened them, or to the `h2` of the section if it is gone.
- The scroll of a long sheet works by keyboard: the reading sheet has no field, so its scroll area needs `tabIndex={0}` and the name of the sheet.
- The two numbers are text, never told apart only by weight.

## Checks

360 and 1280 px, light and dark: the section for Titular, Corretor up to date and with a changed deadline, no deadline; the three sheets; the list with an 80-character name; empty. 320x256: the accept sheet can be read to the end and accepted.
