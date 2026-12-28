# Phase 1 shared patterns

Decisions behind these specs: `../../delivery/decisions.md`, "Phase 1 GO". They win over `../phase-1.md` where the two differ.

The other Phase 1 specs only describe what differs from this file.

## Voice

Speak to the individual broker, who usually works alone: "você", "seus clientes", "seu perfil". Do not assume an agency, a manager or a team. Helpers (assistant, finance) are presented as optional.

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

The area of our team (`/equipe`) is not here: it has a frame of its own, in `platform-entry.md`, and for who is not of the team it does not exist. No page links to it.

## Outside the site

- **A link pasted in a chat** shows, for every page, the title "Imobflix", "Clientes, negócios e finanças do corretor de imóveis em um só lugar." † and `opengraph-image.png`. It is the same for all, so that a link does not tell which page the person was in. The robots of the chats run no script and have no session: it has to be in the first HTML.
- **Icon:** a gold "i" on black, provisional. The icon of the tab, of the home screen and the picture of the link come from `frontend/scripts/brand-images.mjs`.
- **Home screen:** the manifest asks for `display: standalone`, so the icon opens the site as an app of its own: an iPhone only gives the reminders with the site closed to those (`../reminders.md`, part 2). There it has no button of the browser to go back, and nobody tested it yet. With `PUSH_NOTICES_ENABLED=false` it is `browser`, and the icon opens the site in the browser.
- **Search engines:** every page answers `X-Robots-Tag: noindex`. It leaves when the sign-up is open, the final Terms are published and there is a page that presents the system; even then, only for that page, the Terms and the Privacy. It is not a protection: who has the address still gets in.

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
| No answer (network, time out) on submit | "Não foi possível concluir. Verifique sua conexão e tente de novo." In a form that saves: "Não deu para confirmar se foi salvo. Verifique sua conexão e confira antes de repetir." †, or the sentence of that form |
| 5xx on submit | "Não foi possível concluir. O problema é nosso, não da sua conexão. Tente de novo em alguns minutos." In a form that saves: "Não deu para confirmar se foi salvo. Confira antes de repetir." †, or the sentence of that form |
| Either, in a form that registers something new in Clientes, Negócios, Imóveis or Empreendimentos | "Não deu para confirmar se {o que} foi cadastrado.", and what to do next. **The form repeats its code when nothing changed** (Imóveis, Empreendimentos, follow-up, contact, comment): "Toque de novo em {botão}, sem mudar nada: …" †. **It looks for a repeated customer again:** "Toque de novo em {botão}: se ele já estiver em Clientes, você verá o cadastro antes." † **Neither** (a new deal): it says where to look first. Without any answer, "Verifique sua conexão e…" comes before. Once the form is gone there is no button to press: the notice keeps "Confira em {lugar} antes de repetir." |
| 429, wait known | "Muitas tentativas. Tente de novo em {N} minutos." (round up; "1 minuto") |
| 429, wait unknown | "Muitas tentativas. Aguarde um pouco e tente de novo." |
| 403 on a page | title "Acesso não permitido", text "Você não tem permissão para ver esta página.", no retry |
| 403 on an action | "Você não tem permissão para fazer isso." |
| 409 stale version | "Estes dados foram alterados em outro lugar. Recarregue para ver a versão atual." + button "Recarregar" |
| Required field empty | "Preencha este campo." |
| Session ended | on `/entrar`: "Sua sessão terminou. Entre de novo." With something typed on the page that closed, also the lasting notice "O que você digitou não foi salvo." †; of a sending without an answer, that it may have been saved. Signing out in another tab says neither: the person did it |

A 429 shows in the form alert. The main button stays enabled (the server decides), and the values stay.

**Never reveal existence.** No screen says, by text, layout, timing cue or next step, that an e-mail, phone or document is already registered. The one exception is after the person proves the phone is theirs.

## Support contact

Where a text says "Fale com o suporte", the word "suporte" is a `mailto:` link to the support e-mail read from configuration, in one place, never written in a screen. While the value is empty, the sentence shows as plain text, with no broken link. For who is signed out the address itself is in sight, "Escreva para {suporte}." †, because a `mailto:` may open nothing; with no e-mail configured, the text is the one above.

## New components

| Component | Behavior |
|---|---|
| `PasswordField` | Input plus a button inside it, "Mostrar senha" / "Ocultar senha" (`aria-pressed` not used; the name changes). 44 px target. Goes back to hidden on submit. For a new password it also shows the live rules, below |
| `PhoneField` | Fixed "+55" prefix, `type="tel"`, `inputmode="tel"`, `autocomplete="tel-national"`, formats as `(00) 00000-0000`. Accepts a pasted number with +55, spaces or symbols. The label includes "celular com DDD". |
| `CodeField` | **One** input, not six boxes: `inputmode="numeric"`, `tabular-nums text-lg tracking-widest`. Strips anything that is not a digit, then limits to 6, so pasting "123 456" works. Never submits by itself: a mistyped code would spend an attempt. |
| `ResendButton` | While waiting: "Reenviar em 0:42", `aria-disabled` (keeps focus). The visible countdown is `aria-hidden`; the accessible name is "Reenviar código, disponível em instantes". When it ends, a polite live region says once "Você já pode pedir um novo código.". |
| `ConfirmDialog` | shadcn `alert-dialog`. Focus starts on "Cancelar". Destructive button names the action ("Remover membro"), never "OK". Esc cancels. Focus returns to the trigger, or to the section heading if the trigger is gone. |
| `VisibilityBadge` | `Badge` with icon and text: `Globe` "Público" or `Lock` "Privado". |

**Live password rules** (sign-up, reset and change). A `<ul>` under the field, visible from the start, updated on each keystroke:

- "Pelo menos 10 caracteres"
- "Pelo menos um caractere especial, como ! @ # ?"

A pending rule has the `Circle` icon in `text-muted-foreground`; a met one has `CircleCheck` in `text-success`. Each item also carries hidden text, "pendente" or "cumprida", so color and icon are not the only cue. The list is linked by `aria-describedby`; typing announces nothing, except once, politely, "A senha atende às regras." when both are met. An unmet rule turns into an error only on submit.

A special character is anything that is not a letter, a digit or a space; accented letters are letters. Backend and frontend must use this same definition. The 128 limit and common passwords have no live item, only an error:

| Error | Text |
|---|---|
| Too short | "Use pelo menos 10 caracteres." |
| Too long | "Use no máximo 128 caracteres." |
| No special character | "Inclua pelo menos um caractere especial, como ! @ # ?" |
| Common password (from the API) | "Esta senha é muito comum. Escolha outra." |

**Countdowns** come from the server's answer, not from a value written in the frontend, and survive a reload.

The Configurações list, with "Sair", is in `app-shell.md`. Each settings page has the back link "← Configurações", as in `audit-list.md`.
