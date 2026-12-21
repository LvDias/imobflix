# Phase 1 shared patterns

**Status: DRAFT**, like every Phase 1 spec here. Phase 1 has no GO yet. "(depends on Qn)" means the text follows the PO recommendation for question n of `../phase-1.md` and may change with Luan's answer.

The other Phase 1 specs only describe what differs from this file.

## Vocabulary (pt-BR)

| Concept | Say | Never |
|---|---|---|
| Person's login | "cadastro" ("Fazer cadastro") | "conta" |
| `Workspace` | "conta" ("Criar conta") | "workspace" |
| 2FA | "verificação em duas etapas" | "2FA", "TOTP" |
| Member of a workspace | "membro" | "usuário" |

Roles: `owner` "Titular", `admin` "Administrador", `broker` "Corretor", `finance` "Financeiro", `assistant` "Assistente".

## Access layout

Used by every route outside the app shell: `/cadastro`, `/cadastro/verificacao`, `/entrar`, `/entrar/verificacao`, `/recuperar-senha`, `/redefinir-senha`, `/criar-conta`, `/convite`.

- **360 px:** brand name (text, links to `/entrar`) at the top, then one column, `px-4 py-6`, on `bg-background` with no card. Main button full width, 44 px, right after the last field (not fixed: the keyboard would cover it).
- **≥ md:** same column, `max-w-md`, inside a `Card` (`p-6`), centered horizontally, 64 px from the top.
- One `h1` per screen. `<title>`: "{h1} · {brand}". Landmarks: `<header>`, `<main>`. No nav and no skip link, since only the brand comes before the content.

## Form behavior

- Label always visible above the field. Placeholders never replace a label. Optional fields carry "(opcional)" in the label; required ones have no mark.
- Validate on submit; after the first submit, validate again on change. A 422 with `field` goes to that field; without `field`, to the form alert.
- Error text under the field with the `CircleAlert` icon, `aria-invalid`, linked by `aria-describedby`. On submit, focus moves to the first invalid field.
- **Form alert:** `Alert` above the first field, `role="alert"`, for errors that belong to no field. Typed values are kept, except passwords after a 401.
- **Submitting:** button text changes to its "…" form (e.g. "Entrando…"), `aria-disabled`, and a second submit is ignored. Fields stay readable.
- Enter submits. Pasting and password managers are never blocked.
- Focus moves to the `h1` on each new screen. No `autofocus`.

## Shared copy

| Case | Text |
|---|---|
| Network or 5xx on submit | "Não foi possível concluir. Verifique sua conexão e tente de novo." |
| 429, wait known | "Muitas tentativas. Tente de novo em {N} minutos." (round up; "1 minuto") |
| 429, wait unknown | "Muitas tentativas. Aguarde um pouco e tente de novo." |
| 403 on a page | title "Acesso não permitido", text "Você não tem permissão para ver esta página.", no retry |
| 403 on an action | "Você não tem permissão para fazer isso." |
| 409 stale version | "Estes dados foram alterados em outro lugar. Recarregue para ver a versão atual." + button "Recarregar" |
| Required field empty | "Preencha este campo." |
| Session ended | on `/entrar`: "Sua sessão terminou. Entre de novo." |

A 429 shows in the form alert. The main button stays enabled (the server decides), and the values stay.

**Never reveal existence.** No screen says, by text, layout, timing cue or next step, that an e-mail, phone or document is already registered. The one exception is after the person proves the phone is theirs (depends on Q3).

## New components

| Component | Behavior |
|---|---|
| `PasswordField` | Input plus a button inside it, "Mostrar senha" / "Ocultar senha" (`aria-pressed` not used; the name changes). 44 px target. Goes back to hidden on submit. New passwords show the rule below: "De 10 a 128 caracteres. Evite senhas comuns." (depends on Q2) |
| `PhoneField` | Fixed "+55" prefix, `type="tel"`, `inputmode="tel"`, `autocomplete="tel-national"`, formats as `(00) 00000-0000`. Accepts a pasted number with +55, spaces or symbols. The label includes "celular com DDD". |
| `CodeField` | **One** input, not six boxes: `inputmode="numeric"`, `tabular-nums text-lg tracking-widest`. Strips anything that is not a digit, then limits to 6, so pasting "123 456" works. Never submits by itself: a mistyped code would spend an attempt. |
| `ResendButton` | While waiting: "Reenviar em 0:42", `aria-disabled` (keeps focus). The visible countdown is `aria-hidden`; the accessible name is "Reenviar código, disponível em instantes". When it ends, a polite live region says once "Você já pode pedir um novo código.". |
| `ConfirmDialog` | shadcn `alert-dialog`. Focus starts on "Cancelar". Destructive button names the action ("Remover membro"), never "OK". Esc cancels. Focus returns to the trigger, or to the section heading if the trigger is gone. |
| `VisibilityBadge` | `Badge` with icon and text: `Globe` "Público" or `Lock` "Privado". |

**Countdowns** come from the server's answer, not from a value written in the frontend, and survive a reload.

shadcn to add: `field input label checkbox radio-group native-select textarea alert alert-dialog`. No new color token.

## Configurações list in Phase 1

Replaces the one-link list described in `app-shell.md`. Same row style. A row the role cannot open is not rendered.

| Row | Description | Who sees it |
|---|---|---|
| Perfil | "Seus dados profissionais." or "Faltam {N} itens para publicar imóveis." | everyone |
| Segurança | "Senha, verificação em duas etapas e sessões." | everyone |
| Membros | "Quem participa da conta e o que pode fazer." | everyone (depends on Q7) |
| Plano e uso | "Seu plano e o uso deste mês." | Titular, Administrador (depends on Q7) |
| Auditoria | as in `app-shell.md` | Titular, Administrador (depends on Q7) |

Below the list, separated by a border: the signed-in person's name and the button "Sair" (`variant="outline"`, icon `LogOut`). It signs out with no confirmation and goes to `/entrar`. If it fails: toast "Não foi possível sair. Tente de novo.", and the person stays signed in.

If the profile summary fails to load, the Perfil row keeps its default description. Each settings page has the back link "← Configurações", as in `audit-list.md`.
