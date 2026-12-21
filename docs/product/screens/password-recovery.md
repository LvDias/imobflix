# Password recovery (`/recuperar-senha`, `/redefinir-senha`)

**DRAFT.** Uses `access-shared.md`. Criteria 14, 15, 31, 32. The method, a single-use link valid for 30 minutes, depends on Q6.

## Request (`/recuperar-senha`)

- `h1`: "Recuperar senha"
- Text: "Informe seu e-mail e enviaremos um link para criar uma nova senha."
- Field "E-mail", `autocomplete="username"`.
- Button: "Enviar link" / "Enviando…". Link: "Voltar para Entrar".

**After sending** (always the same, whether or not the e-mail has a login), the form gives way to:

- `h1`: "Confira seu e-mail"
- Text: "Se {e-mail} tiver um cadastro, o link chega em alguns minutos. Ele vale por 30 minutos e funciona uma vez."
- "Não chegou? Confira o spam." and the `ResendButton` "Enviar de novo".
- Link: "Usar outro e-mail" returns to the form.

States: invalid e-mail (same text as sign-up); 429 with the shared copy, identical for known and unknown e-mails (depends on Q1); network error. No phone option, on purpose.

## New password (`/redefinir-senha`)

- `h1`: "Criar nova senha"
- Text: "Ao salvar, você sairá de todos os aparelhos."
- Field "Nova senha": `PasswordField`, `autocomplete="new-password"`, same rule and errors as sign-up (depends on Q2).
- Button: "Salvar nova senha" / "Salvando…"

### States

- **Opening the page does not use up the link;** only saving does. E-mail scanners open links on their own.
- The token leaves the address bar as soon as the page loads.
- **Link expired, used, invalid or missing:** the form gives way to the title "Este link não vale mais", text "Ele pode ter expirado ou já ter sido usado.", button "Pedir novo link" → `/recuperar-senha`. One text for all four cases.
- **Success:** `/entrar` with "Senha alterada. Entre com a nova senha." It does not sign in, and two-step verification is still asked.
- **422 / 429 / network:** shared patterns. The link stays usable after a 422.

## Layout

Access layout, one column at every width.

## Keyboard and screen readers

When the form gives way to a message, focus moves to the new `h1`. Resending is announced politely: "Pedido enviado."
