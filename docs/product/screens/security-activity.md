# Security activity (`/configuracoes/seguranca/atividade`)

Criterion 14 of `../accounts-and-team.md`. Uses `access-shared.md`. The place of the link in the other screens is in `security.md`, `app-shell.md`, `workspace-creation.md` and `audit-list.md`.

## Purpose

Let a person see what happened to their own access and personal data, notice what they did not do, and act on it. Read-only. Nobody else reads it, not even the owner of an account. Works with or without an active account.

## Place

**A page of its own**, opened from Segurança. Not a section there: that page already has many sections, and "Aparelhos conectados" already owns `?pagina`.

- Segurança gets a card, after "Aparelhos conectados": `h2` "Atividade de segurança", text "Entradas, trocas de senha e outras mudanças no seu acesso e nos seus dados.", text link "Ver atividade".
- No new row in Configurações.

### Without an active account

`/configuracoes/seguranca` and this page are the only ones of the app that open without an account: seeing a sign-in you do not recognise is useless if you cannot change the password. The list of paths is in `session-guard.tsx`, and a test walks every route of the app.

- The way in: text link "Segurança do seu acesso" next to "Sair" (above it at 360 px), in "Escolha uma conta" and in `/criar-conta`.
- The shell shows only the brand, with no menu and no account, as in "Escolha uma conta". Nothing of an account is requested, and `?conta=` is ignored.
- On Segurança the back link reads "← Voltar" and goes to `/`, where the guard decides again. With an account it stays "← Configurações".
- Session ended elsewhere: the page is dropped, then `/entrar`, which comes back here. An account opened in another tab also drops the page, with what was typed, recovery codes included: the person can create others.

## Page

1. Back link "← Segurança". `h1`: "Atividade de segurança". `<title>`: "Atividade de segurança · {brand}".
2. Description: "O que aconteceu com seu acesso e seus dados pessoais. Só você vê esta página."
3. Card "Não reconhece alguma atividade?" (below), **before the list**: it must be found without scrolling 20 rows.
4. The list, with a visually hidden `h2` "Atividades".
5. Pagination, then in `text-sm text-muted-foreground`: "O que aconteceu antes de este registro existir não aparece aqui." It shows on every page and in the empty state. **No retention period anywhere** (open with legal).

### "Não reconhece alguma atividade?"

`Card`, `h2`, always open, no alert colors: most visits are routine.

- "Altere sua senha. As outras sessões serão encerradas." with the link "Alterar senha" → `/configuracoes/seguranca#senha`
- "Confira se o e-mail, o celular e a verificação em duas etapas estão como você deixou." with the link "Conferir dados de acesso" → `/configuracoes/seguranca`
- "Algo continua errado? Fale com o suporte." (the second sentence is the existing `SupportContact`)

An `<ol>`: the password comes first because it also closes the door. The links do not open a form by themselves; `#senha` opens that row and puts the focus on its `h2`, which needs the id.

No action inside a row: the API gives no session id, on purpose, and ending one session does not help if someone knows the password.

## Rows

`<ul>` in a `Card` with `divide-y`. Each `<li>`: icon (`aria-hidden`), title (`font-semibold`), detail when there is one (`text-sm`), then date and mark (`text-sm text-muted-foreground`).

- **Date:** `<time>`, "23/12/2026 14:05", `America/Sao_Paulo`, `tabular-nums`; same formatter as Auditoria.
- Rows are not links and do not take focus.

| `event` | Icon | Title | Detail |
|---|---|---|---|
| `session_started` | `LogIn` | Entrada no {brand} | |
| `session_ended` | `LogOut` | Sessão encerrada | |
| `all_sessions_ended` | `LogOut` | Todas as sessões encerradas | |
| `session_ended_token_reused` | `TriangleAlert` | **Sessão encerrada por segurança** | Um código de acesso antigo foi usado de novo. Pode ter sido uma falha do navegador ou outra pessoa com uma cópia do seu acesso. |
| `password_changed` | `KeyRound` | Senha alterada | As outras sessões foram encerradas. |
| `password_recovered` | `KeyRound` | Senha redefinida pelo link de recuperação | Todas as sessões foram encerradas. |
| `two_factor_enabled` | `ShieldCheck` | Verificação em duas etapas ativada | |
| `two_factor_disabled` | `TriangleAlert` | **Verificação em duas etapas desativada** | Seu acesso ficou protegido só pela senha. |
| `recovery_code_used` | `KeyRound` | Código de recuperação usado | Ele não funciona de novo. |
| `email_changed` | `Mail` | E-mail alterado | |
| `phone_changed` | `Smartphone` | Celular alterado | |
| `profile_changed` | `UserRound` | Perfil alterado | |
| `bank_details_changed` | `Landmark` | Dados bancários ou Pix alterados | |
| `profile_revealed` | `Eye` | Dado protegido do perfil exibido | Um dado que fica oculto no perfil foi aberto. |
| `marketing_consent_granted` | `Megaphone` | Novidades e ofertas autorizadas | |
| `marketing_consent_withdrawn` | `Megaphone` | Autorização de novidades e ofertas retirada | |
| `morning_email_turned_on` | `Mail` | E-mail da manhã ligado † | |
| `morning_email_turned_off` | `Mail` | E-mail da manhã desligado † | |
| anything else | `ShieldCheck` | Outra atividade de segurança | |

- No row says "conta": in this product it means the workspace, and these events belong to the person.
- The unknown event never shows the raw code, unlike Auditoria: this page is for everyone.
- **Highlight only two:** `session_ended_token_reused` and `two_factor_disabled`, with the icon in `text-warning`. No background, no red, no badge: the title already says it, so color is never alone. Highlighting more would make the two easy to miss. A sign-in is not highlighted either; it is the most common row.
- The texts never name the device, the address, the number or the field. The API does not have them.

### Mark and channel

- `is_current_session`: `Badge variant="secondary"` **"Nesta sessão"**. Not "Este aparelho", the mark of the sessions list: after signing out and in again on the same phone, older rows lose the mark, and "Este aparelho" missing would suggest another device.
- For the same reason, no mark is shown for the opposite ("outra sessão").
- `channel`: **not shown**. By the plan it is `web` for everything except the reused token, whose text already explains it.

## Layout

- **360 px:** the row stacks title, detail, then date and mark on a line that wraps. `p-4`. Links of the card on their own line, 44 px.
- **≥ md:** `max-w-2xl`, like Segurança. Title and detail on the left; date and mark on the right, aligned to the top, date not wrapping. No table: two columns do not need one.

## States

- **Loading:** header and the "Não reconhece" card at once; 5 skeleton rows, `aria-busy`, "Carregando atividades…".
- **Empty:** possible at launch for whoever was already signed in. `EmptyState`, icon `ShieldCheck`, "Nenhuma atividade ainda", "O que acontecer com seu acesso e seus dados a partir de agora aparece aqui."
- **Error:** shared error state, "Não foi possível carregar sua atividade.", with retry. The "Não reconhece" card stays. If a next page fails, the old rows stay, as in Auditoria.
- **Page past the end:** as in Auditoria, "Esta página não existe", "Ir para a primeira página". Invalid `?pagina`: page 1, with `replace`.
- **Signed out (401):** the usual path to `/entrar`, coming back here.
- No 403 state: the person always may read their own record.
- **Pagination:** shared, 20 per page, only when there is more than one page. The list is read again when the page opens, so a password just changed is there.

## Keyboard and screen readers

- Order: back link → the links of the card → pagination.
- Changing page or trying again moves the focus to the hidden `h2` "Atividades"; the pagination label announces the page.
- After following "Alterar senha", the focus is on the `h2` "Senha".

## Checks

- 360 and 1280 px, light and dark: full list with every event, both highlights, the mark, empty, error.
- 320x256: nothing fixed, everything reachable.
- Without an account: from the choice and from `/criar-conta`, open Segurança, open the activity, change the password, go back.
- The page never shows a raw event code.

## Not included

Filters, export, device name, IP or place, and a "não fui eu" button per row. Nobody asked for them, and the first two only pay off with a long history.
