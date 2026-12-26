# Security (`/configuracoes/seguranca`)

Uses `access-shared.md`. Criteria 30, 33 to 38. Active sessions are the last section of this page: see `sessions.md`.

## Page

- Back link "← Configurações", or "← Voltar" to `/` without an active account (`security-activity.md`). `h1`: "Segurança".
- Sections, each a `Card` with an `h2`: "E-mail e celular", "Senha", "Verificação em duas etapas", "Novidades e ofertas", "Sessões ativas", "Atividade de segurança" ("Entradas, trocas de senha e outras mudanças no seu acesso e nos seus dados.", link "Ver atividade"). Last, only for who accepted the rule of an agency, "Regras que aceitei" (`agency-rule.md`).
- `#senha` in the address puts the focus on the `h2` "Senha".
- Each action opens **inside its card**, not in a dialog, so an accidental Esc or outside tap cannot lose a code. One open form at a time; "Cancelar" closes it. **After a code was asked for,** or with the key of the two steps on the screen, no other form opens in its place: the other buttons stay in reach, do nothing and say "Antes, confirme o código do e-mail ou cancele." † ("do celular"), or "Antes, termine de ativar as duas etapas ou cancele." † Ending a session never waits.
- **360 px:** one column, full-width buttons. **≥ md:** `max-w-2xl`, buttons at natural width.

## E-mail e celular

Rows "E-mail" and "Celular" with the current value and the button "Alterar" (accessible names "Alterar e-mail", "Alterar celular").

1. "Novo e-mail" or "Novo celular com DDD", plus "Senha atual". Button "Enviar código". Text: "O atual continua valendo até você confirmar o novo."
2. `CodeField` with "Confirmar", and the resend timer. The phone code goes only by WhatsApp. States and texts as in `verification.md`.

- After step 1, for any e-mail: "Se este e-mail puder ser usado, o código chega em alguns minutos." An e-mail that has another login gets the same answer.
- Phone that belongs to another login: said only after the right code, "Este celular já está em uso em outro cadastro. Use outro número."
- Same as the current one: "Este já é o seu e-mail." / "Este já é o seu celular."
- Success: toast "E-mail alterado." / "Celular alterado.", and the text "Avisamos no seu e-mail anterior." / "Enviamos um aviso para o seu e-mail."
- Leaving halfway changes nothing.

## Senha

- "Senha atual" (`current-password`) and "Nova senha" (`new-password`, live rules from `access-shared.md`). Text: "Seu acesso continua aberto aqui e será encerrado nos outros aparelhos."
- Button "Alterar senha" / "Alterando…". Success: toast "Senha alterada. As outras sessões foram encerradas."
- Wrong current password, here and in every form of this page: on the field, "Senha incorreta." It must not sign the person out.
- **Lost answer** (none, or an error of the server): "Não deu para confirmar se a senha foi alterada. Para conferir, saia e entre com a senha nova. Se não funcionar, use a de antes." † (without connection, "Verifique sua conexão." first). From then on it stays beside any other refusal, "Senha incorreta." included, also after "Cancelar", until a change works. The page never tries the new password by itself, and the sessions are read again.

## Verificação em duas etapas

**Off:** "Desativada". Text: "Além da senha, pediremos um código do seu celular. Assim, uma senha vazada não basta para entrar." Button "Ativar".

**Turning on, 4 steps:**

1. "Etapa 1 de 4: confirme sua senha". "Senha atual" and "Continuar". The key is created only after the right password, so an open session alone cannot lock the owner out.
2. "Etapa 2 de 4: adicione ao aplicativo". "Use um aplicativo autenticador, como o Google Authenticator."
   - **360 px:** first the button "Abrir no aplicativo" (`otpauth://`), then "Ou copie a chave" with the key in groups of four (`font-mono`) and "Copiar chave". The QR code sits behind "Mostrar QR code": it is little use on the phone that shows it.
   - **≥ md:** QR code (200 px, dark on white in both themes, `alt="QR code para o aplicativo autenticador"`) and the key beside it.
   - The QR code is an SVG from our API or made by a local library. Never an external service: it would receive the secret.
3. "Etapa 3 de 4: confirme o código". `CodeField`, "Ativar verificação". Error: "Código incorreto. Confira também se o horário do celular está certo."
4. "Etapa 4 de 4: guarde os códigos de recuperação". It is already on at this point.
   - "Se você perder o celular, use um destes códigos para entrar. Cada um funciona uma vez. **Eles não serão mostrados de novo.**"
   - The 10 codes in an `<ol>`, `font-mono`, one column at 360 px and two from md. Buttons "Copiar códigos" ("Copiado") and "Baixar" (`.txt`).
   - Checkbox "Guardei os códigos em um lugar seguro." and button "Concluir". Without the tick: "Confirme que você guardou os códigos."
   - Closing the tab here triggers the browser's own warning.

Leaving in steps 1 to 3 keeps it off, and the next attempt starts with a new key.

**On:** `ShieldCheck` "Ativada" · "Restam {N} de 10 códigos de recuperação". With 3 or fewer, in `text-warning` with an icon: "Restam poucos códigos. Para gerar outros, desative e ative de novo." With 1: "Se ainda tem o aplicativo, desative e ative de novo para gerar outros. Se perdeu o celular, use este último código agora para desativar: sem ele, não dá para desativar nem entrar de novo." † With 0: "Se ainda tem o aplicativo, desative e ative de novo para gerar outros. Se não tem, não saia desta conta e fale com o suporte." † Button "Desativar".

**Turning off:** "Senha atual" and "Código do aplicativo", with "Usar um código de recuperação". Text: "Sua conta ficará protegida só pela senha." Destructive button "Desativar verificação". Wrong password or code: "Senha ou código incorretos." Success: toast "Verificação em duas etapas desativada."

**Lost answer, or a conflict:** only a reading made now, for up to 10 s, says how it is. A failed one never counts as off or on. Each text opens with what to do.

| | Turning on | Turning off |
|---|---|---|
| Read as on | "Não apague o Imobflix do aplicativo autenticador: você precisa dele para entrar. A verificação está ativada, mas os códigos de recuperação não apareceram aqui. Se você não os guardou, espere o aplicativo mostrar um código novo, desative a verificação e ative de novo: outros códigos vão aparecer." † | "Tente de novo. Se usou o aplicativo, digite o código que ele mostra agora. A verificação ainda aparece ativada." † |
| Read as off | "Toque de novo em Ativar verificação, com o código que o aplicativo mostra agora. A verificação ainda aparece desativada." † After a conflict: step 1, "Esta ativação não vale mais. Comece de novo." | The success |
| Not read | "Não apague o Imobflix do aplicativo autenticador: ele pode ser necessário para entrar. Não deu para confirmar se a verificação foi ativada. Toque em Conferir de novo." † | "Não apague ainda o Imobflix do aplicativo autenticador: não deu para confirmar se a verificação foi desativada. Toque em Conferir de novo. Até lá, só a senha pode estar protegendo sua conta." † |

While it was not read, "Conferir de novo" † reads again, "Cancelar" too, and the card shows the doubt in place of "Ativada" or "Desativada" until a reading works. After a doubt, finding it on also shows the notice about the codes. A reading closes the open form only when it changed under it, to what was asked. The codes cannot be shown again: the server keeps only their hashes.

## Novidades e ofertas

Criterion 78. Checkbox "Quero receber novidades e ofertas do {brand}" (`marketingConsentText` in `lib/legal.ts`, the same text as in sign-up), saved on click. Help: "É opcional e você pode mudar quando quiser.", with "Autorizado em {date}." before it while given. Success: toast "Autorização registrada." / "Autorização retirada.". A failure returns to the saved choice and shows the form alert; without an answer the choice is read again, with "Não deu para confirmar se a autorização foi registrada. Veja se a caixa abaixo está como você quer antes de repetir." † (or "retirada"); an outdated text (422) shows the API message.

## States

- **Loading:** each card shows its own skeleton. **Load error:** shared error state inside the card; the others still work.
- **429**, **network, 5xx:** form alert inside the open form.
- **A lost answer in "E-mail e celular"** (no answer, or a 5xx that is not the 502 of the sending) never says that it failed. "Enviar código": "Não deu para confirmar se o código foi enviado. Toque de novo em Enviar código; se chegar mais de um, use o último." † "Reenviar código": "… Veja se ele chegou antes de pedir outro: só o último código vale." † "Confirmar": "Não deu para confirmar se o e-mail foi alterado. Confira o valor atual, aqui em Segurança, antes de repetir." †, with the current value read again. Without any answer, each one starts with "Verifique sua conexão e…".
- No empty state on this page.

## Keyboard and screen readers

- Opening a form focuses its first field; "Cancelar" and success return focus to the button that opened it, or to the `h2` if it is gone.
- Each activation step moves focus to its heading (`h3`).
- "Copiado" is announced politely. The key is read in groups. If copying fails: "Não foi possível copiar. Selecione o texto e copie."
