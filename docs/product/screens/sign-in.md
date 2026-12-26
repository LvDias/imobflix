# Sign-in (`/entrar`, `/entrar/verificacao`)

Uses `access-shared.md`. Criteria 6, 14, 15, 18, 25, 32, 37.

## Password step (`/entrar`)

- `h1`: "Entrar". Below it: "Imobflix: clientes, negócios e finanças do corretor de imóveis." †
- "E-mail": `type="email"`, `autocomplete="username"`.
- "Senha": `PasswordField`, `autocomplete="current-password"`, no password rules.
- Link after the password: "Esqueci minha senha" → `/recuperar-senha`.
- Button: "Entrar" / "Entrando…"
- Below: "Ainda não tem cadastro? **Fazer cadastro**". Then, when there is a support e-mail, "Dúvidas? Escreva para {suporte}." †

### States

- **Notice above the form** when arriving from another flow: session ended (shared copy); password reset: "Senha alterada. Entre com a nova senha."
- **401:** form alert "E-mail ou senha incorretos." The same text for a wrong password, an unknown e-mail and an e-mail not yet confirmed. The password is cleared and focus goes to it.
- **Help for whoever stopped halfway**, shown under the alert on every 401: "Não terminou o cadastro? Faça o cadastro de novo com o mesmo e-mail." With the sign-up closed and no invitation open in this browser: "Não terminou o cadastro? Abra de novo o link do convite, neste navegador. Se ele não vale mais, peça outro a quem convidou você." † The invitation may still hold, and only not have been opened in this browser. Whether it is closed is asked with the first attempt, whatever its answer, and if that is not known the first text stays. It reveals nothing about any e-mail, because it always appears and is the same for all of them.
- **429:** shared copy, and below it "Não lembra a senha? Toque em **Esqueci minha senha**." †, with the link. The same for any e-mail.
- **Success, by priority:** phone still to confirm → `/cadastro/verificacao`; two-step on → `/entrar/verificacao`; no workspace → `/criar-conta`, or `/convite` if the person came from it; otherwise the page they wanted, or `/`.
- The return address (`?voltar=`) accepts only an internal path; anything else goes to `/`.
- **Already signed in:** redirect to `/`.

## Second step (`/entrar/verificacao`)

- `h1`: "Verificação em duas etapas"
- Text: "Digite o código de 6 dígitos do seu aplicativo autenticador."
- `CodeField`, label "Código do aplicativo", `autocomplete="one-time-code"`.
- Button: "Confirmar" / "Confirmando…"
- Button-link: "Usar um código de recuperação". Link: "Voltar para o início do acesso" → `/entrar`.

**Recovery code**, same page:

- Text: "Digite um dos códigos que você guardou ao ativar a verificação. Cada um funciona uma vez."
- Text input, label "Código de recuperação", `autocomplete="off"`, `autocapitalize="none"`, `spellcheck="false"`. Case, spaces and hyphens are ignored.
- Button-link: "Usar o aplicativo autenticador".
- Help: "Perdeu o celular e os códigos? Escreva para {suporte}." †

**Without an answer,** the code may have been spent, because each one works once: "Não deu para confirmar se você entrou. Digite o próximo código que o aplicativo mostrar." † With a recovery code: "Toque de novo em Confirmar; se este código for recusado, ele já foi usado: digite outro." †

### States

- **Wrong code:** "Código incorreto. Confira e tente de novo." An app code already used gets the same text plus "Espere o próximo código do aplicativo."; this second sentence always appears for app codes.
- **Recovery code wrong or used:** "Código incorreto ou já usado."
- **429**: shared copy. It counts app and recovery codes together, so switching does not help.
- **Password step expired or page opened directly:** go to `/entrar` with "Entre de novo para continuar."
- **Signed in with a recovery code:** toast "Você usou um código de recuperação. Restam {N}." Turning the verification off also takes a code, so the last two are warnings that stay until closed. With 1 left: "Você usou um código de recuperação. Resta 1. Se você perdeu o celular, use este último agora em Segurança para desativar a verificação: sem ele, não dá para desativar nem entrar de novo." † With 0: "Você usou seu último código de recuperação. Se ainda tem o aplicativo, desative e ative a verificação em Segurança para gerar outros. Se não tem, não saia desta conta e fale com o suporte." †

## Layout

Access layout, one column at every width, both steps.

## Keyboard and screen readers

- Tab order: brand → e-mail → password → "Mostrar senha" → "Esqueci minha senha" → "Entrar" → "Fazer cadastro".
- Switching between app and recovery code moves focus to the new field, whose label and text are announced.
