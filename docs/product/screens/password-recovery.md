# Password recovery (`/recuperar-senha`, `/redefinir-senha`)

Uses `access-shared.md`. Criteria 14, 15, 31, 32. Method: a single-use link valid for 90 minutes. A new one leaves the previous ones working, and using one ends them all.

## Request (`/recuperar-senha`)

- `h1`: "Recuperar senha"
- Text: "Informe seu e-mail e enviaremos um link para criar uma nova senha."
- Field "E-mail", `autocomplete="username"`.
- Button: "Enviar link" / "Enviando…". Link: "Voltar para Entrar".

**After sending** (always the same, whether or not the e-mail has a login), the form gives way to:

- `h1`: "Confira seu e-mail"
- Text: "Se {e-mail} tiver um cadastro, o link chega em alguns minutos. Ele vale por 90 minutos e funciona uma vez."
- "Não chegou? Confira o spam." and the `ResendButton` "Enviar de novo".
- Link: "Usar outro e-mail" returns to the form.

States: invalid e-mail (same text as sign-up); 429 with the shared copy and "Se já chegou um link no seu e-mail ou no spam, abra o mais recente: ele pode ainda valer." †, identical for known and unknown e-mails; a lost answer, "Não deu para confirmar se o pedido foi enviado. Veja se o e-mail chegou antes de pedir de novo." †, also the same for both. No phone option, on purpose.

## New password (`/redefinir-senha`)

- `h1`: "Criar nova senha"
- Text: "Ao salvar, você sairá de todos os aparelhos."
- Field "Nova senha": `PasswordField`, `autocomplete="new-password"`, live rules and errors from `access-shared.md`.
- Button: "Salvar nova senha" / "Salvando…"

### States

- **Opening the page does not use up the link;** only saving does. E-mail scanners open links on their own.
- The token leaves the address bar as soon as the page loads.
- **Link expired, used, invalid or missing:** the form gives way to the title "Este link não vale mais", text "Ele pode ter expirado ou já ter sido usado.", button "Pedir novo link" → `/recuperar-senha`. One text for all four cases, but one: the same link refused after a lost answer may have worked the first time. Then the text is "A tentativa anterior pode ter dado certo. Tente entrar com a senha nova. Se não funcionar, peça um novo link." †, with "Entrar" before "Pedir novo link", and as the main button.
- **Success:** `/entrar` with "Senha alterada. Entre com a nova senha." It does not sign in, and two-step verification is still asked.
- **422 / 429:** shared patterns. A notice above the form takes the focus, and comes into view; a refused password keeps it on its field. The link stays usable after a 422.
- **Lost answer** (none, or an error of the server): "Não deu para confirmar se a senha foi alterada. Tente entrar com a senha nova." † (without connection, "Verifique sua conexão." first), with the button "Entrar". The form stays: if nothing arrived, the link still works.

## Layout

Access layout, one column at every width.

## Keyboard and screen readers

When the form gives way to a message, focus moves to the new `h1`. Resending is announced politely: "Pedido enviado."
