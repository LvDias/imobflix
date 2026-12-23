# Workspace creation (`/criar-conta`)

Uses `access-shared.md`. Criteria 39 to 41, 53.

## Purpose

Open the workspace of a verified person. It is where they land until they have one.

## Content

- `h1`: "Criar sua conta"
- Text: "É aqui que ficam seus clientes, imóveis e finanças. Se alguém ajuda você, dá para convidar depois."

| Field | Label | Notes |
|---|---|---|
| `name` | "Nome da conta" | starts with the sign-up name; help: "Pode ser seu nome profissional." Error: "Informe um nome para a conta." |
| document type | radio group "Titular da conta": "Pessoa física (CPF)" / "Pessoa jurídica (CNPJ)" | starts on CPF |
| `document` | "CPF" or "CNPJ" | below |

- **CPF:** `inputmode="numeric"`, formats as `000.000.000-00`. Error: "CPF inválido. Confira os números."
- **CNPJ:** regular text keyboard, because new numbers may have letters (`../research/phase-1-providers.md`, section 5). Both formats are valid; the last 2 characters are always digits. Converts to upper case, formats as `00.000.000/0000-00`. Error: "CNPJ inválido. Confira os caracteres."
- The type is a choice, not guessed, so CPF users get the numeric keypad.
- Why we ask, right under the field: "Usamos o documento para identificar o titular e evitar contas repetidas. Ele é privado e não aparece nos anúncios."
- Button: "Criar conta" / "Criando…"
- Below, separated by a border: "Recebeu um convite? Abra o link do e-mail para entrar na conta de quem convidou você.", the link "Segurança do seu acesso" (`security-activity.md`) and the button "Sair".

## Kind of account

Only while the server says `agency_creation_enabled`; otherwise the form above does not change.

- First comes only the radio group "Tipo da conta", with nothing chosen, and the button. Help: "Não dá para mudar o tipo depois." Error: "Escolha o tipo da conta."
- "Corretor individual" ("Você trabalha por conta própria.") and "Imobiliária" ("Você convida corretores para a sua equipe."). The other fields show up after the choice.
- **Imobiliária:** the name starts empty, with the help "O nome da sua imobiliária."; no "Titular da conta", only "CNPJ": "Usamos o CNPJ para identificar a imobiliária e evitar contas repetidas. Ele é privado e não aparece nos anúncios." A name already typed stays when the kind changes; a CPF is cleared. Back to "Corretor individual" with no document typed, it starts on CPF again.
- Turned off with the form open (403 `agency_unavailable`): alert "Ainda não é possível criar conta de imobiliária.", and the kind stays on the screen, to be changed.

## Layout

- **360 px:** one column; the two radios stacked, 44 px rows.
- **≥ md:** radios side by side.

## States

- **Loading:** none; static form.
- **Document already has a workspace**: on the field, "Não foi possível usar este documento. Fale com o suporte." It does not say why.
- **429**: shared copy.
- **Network or 5xx:** shared copy. If the first attempt did go through, trying again leads into the workspace created, not to an error.
- **Already has a workspace:** redirect to `/`.
- **Success:** `/configuracoes/perfil?etapa=identificacao`, with the toast "Conta criada. Agora complete seu perfil." The profile offers "Fazer depois".

## Keyboard and screen readers

Radios in a `<fieldset>` with `<legend>`, moved with the arrow keys. Changing the type clears the document and its error, and keeps focus on the radio. The reason text is linked to the field by `aria-describedby`.
