# Workspace creation (`/criar-conta`)

Uses `access-shared.md`. Criteria 39 to 41, 53.

## Purpose

Open the workspace of a verified person. It is where they land until they have one.

## Content

- `h1`: "Falta só este passo" †; the title of the tab is "Criar sua conta"
- Text: "Você já tem o seu acesso. Agora crie a conta onde ficam seus clientes, negócios e finanças. Se alguém ajuda você, dá para convidar depois." † It never speaks of properties, which may be off. Who opened an invitation goes to it, and not here. An invitation only to create an account is forgotten as soon as the person has signed up, and leads here with `?convite=conta`: neither text about a received invitation shows. Limit: who leaves at this point and comes back by signing in reads them, like anybody else.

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
- Before the form, only for who has no account at all: "Recebeu um convite? Antes de criar a conta, abra de novo o link do e-mail, neste navegador." † The invitation lives in the browser that opened it, so who signed up in another one arrives here, and so does who was invited only to create an account and left this page before the end. The page says it to everybody, with sign-up open or closed, because it does not know whether there is an invitation nor of which kind: the text has to be true for both.
- Below, separated by a border: the link "Segurança do seu acesso" (`security-activity.md`) and the button "Sair".

## Kind of account

Only while the server says `agency_creation_enabled`; otherwise the form above does not change.

- First comes only the radio group "Tipo da conta", with nothing chosen, and the button. Help: "Não dá para mudar o tipo depois." Error: "Escolha o tipo da conta."
- "Corretor individual" ("Você trabalha por conta própria.") and "Imobiliária" ("Você convida corretores para a sua equipe."). The other fields show up after the choice.
- **Imobiliária:** the name starts empty, with the help "O nome da sua imobiliária."; no "Titular da conta", only "CNPJ": "Usamos o CNPJ para identificar a imobiliária e evitar contas repetidas. Ele é privado e não aparece nos anúncios." A name already typed stays when the kind changes; a CPF is cleared. Back to "Corretor individual" with no document typed, it starts on CPF again.
- Turned off with the form open (403 `agency_unavailable`): alert "Ainda não é possível criar conta de imobiliária.", and the kind stays on the screen, to be changed.

- **From what waits after leaving an agency** (`?tipo=individual`, only with `departures_enabled`) †: "Corretor individual" comes chosen, with "Os clientes e imóveis que esperam por você chegam só na conta individual." in place of its description. The person may still choose the other one.
- **Something waits** (`GET /departures`, only with `departures_enabled`) †, below the title, also for who has another account open, and never when creating an agency from the list of accounts: "**{3 clientes e 2 imóveis} esperam por você.** Crie a conta individual para receber.", the sum of every departure, and "Ver sua saída", or "Ver suas saídas" when more than one has something.

## Another account

`/criar-conta?tipo=imobiliaria` or `?tipo=individual`, from the list of accounts, for who has one open. Without an account `tipo=imobiliaria` is ignored, except by the title of the tab, which the server writes without knowing the person; with one, an address that is not offered to the person goes to `/`. This is decided once, when the page first knows the person.

- "Voltar" to `/`; title and button "Criar imobiliária" or "Criar conta individual"; "Esta conta fica separada das suas outras. Só quem for convidado para ela vê o que for cadastrado nela. Não dá para mudar o tipo depois." No "Tipo da conta" and nothing below the form.
- **Result:** "A conta está pronta", "Ela já aparece na sua lista de contas. Você continua na conta atual até trocar.", then "Conta nova" and "Conta atual" with the whole name, kind and role. "Abrir a conta" / "Trocando…" and "Ficar na conta atual", each described to screen readers by the account it is about. The API answers the same for an account the person already owned, so the title does not say "criada". Without an active account, only "Abrir a conta".
- **The document of the open account**, which only its Titular gets as a success: "Esta conta já é sua", "Você já está em {conta}.", "Ir para o Início". Anyone else sees the common error on the field.
- **409 `conflict`:** "Você já é titular de uma conta individual. Cada pessoa pode ter só uma." **409 `refused`** (limit of agencies): the text of the API, with the support link. What was typed stays.

## Layout

- **360 px:** one column; the two radios stacked, 44 px rows.
- **≥ md:** radios side by side.

## States

- **Loading:** none; static form.
- **Document already has a workspace**: on the field, "Não foi possível usar este documento. Fale com o suporte." It does not say why.
- **429**: shared copy.
- **Network or 5xx:** "Não deu para confirmar se a conta foi criada. Toque de novo em Criar conta, sem mudar nada: ela não é criada duas vezes." †, with the name of the button, and "Verifique sua conexão e toque…" without any answer. For an agency, also "Para corrigir algo, atualize a página antes: se ela já foi criada, aparece nas suas contas." †, since another document makes another agency. If the first attempt did go through, trying again leads into the workspace created, not to an error.
- **Already has a workspace, without `tipo`:** redirect to `/`. Created meanwhile in another tab: also `/`, with the text of the 409 `conflict` above.
- **Success:** `/`, with the toast "Conta criada." Início invites to the first customer and, below, to the profile (`phase-2-agenda.md`).

## Keyboard and screen readers

Radios in a `<fieldset>` with `<legend>`, moved with the arrow keys. Changing the type clears the document and its error, and keeps focus on the radio. The reason text is linked to the field by `aria-describedby`.
