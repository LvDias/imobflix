# Broker profile (`/configuracoes/perfil`)

Uses `access-shared.md`. Criteria 47 to 52. The profile belongs to the person, not the workspace; only that person sees the private part. There is no birth date.

## Purpose

Collect the full professional profile in short steps, saving each one, and show what is still missing to publish.

## Page

- Back link "← Configurações". `h1`: "Perfil". Text: "Preencha aos poucos. Cada etapa fica salva."
- **Publishing summary**, first block:
  - Missing: one closed line (`Fold`), "Faltam {N} itens no seu perfil" with their names under it. Open: a list of links to the exact field: "Documento", "CRECI", "Foto", "Endereço", "Área de atuação". Text: "Você pode usar o sistema normalmente. Isso será pedido quando der para publicar imóveis."
  - Intern CRECI: the item stays in the list as "CRECI", with "O CRECI de estagiário não permite anunciar em nome próprio." That text stays in sight with the list closed. It also shows under "Tipo" when "Estagiário" is chosen.
  - CRECI "Suspenso" or "Cancelado": the item stays in the list as "CRECI", with "Só um CRECI ativo permite publicar imóveis." That text stays in sight with the list closed. It also shows under "Situação" when one of them is chosen.
  - Complete: `CircleCheck` + "Seu perfil está completo." With the check of the CRECI on, and while it is not `checked`, also "Falta a conferência do CRECI." † with the link "Ver". It is not an item of the list: the check does not hold publishing here.
- **Step list** (`StepList`): the six steps, each with a status in text and icon: "Completa", "Incompleta", "Não iniciada". Any step opens in any order; the step lives in the URL (`?etapa=`).

## Steps and fields

Marks: **P** needed to publish. Visibility: Pub / Priv. Public: the brief's list plus specialties and languages. Everything else is private.

**1. Identificação (`identificacao`)**

| Field | Visibility | Notes |
|---|---|---|
| "Nome completo" | Priv | starts with the sign-up name |
| "Nome profissional" | Pub | "Como você aparece nos anúncios." |
| "CPF" / "CNPJ" **P** | Priv, masked | same radio and errors as `workspace-creation.md`. For the owner, starts with the holder's document from the workspace when it is a CPF, already saved and masked; a CNPJ is not copied |
| "Foto de perfil" **P** | Pub | `PhotoField` |

**2. CRECI (`creci`)**

| Field | Visibility | Notes |
|---|---|---|
| "Número do CRECI" **P** | Pub | text keyboard: the number may have letters, such as `E-123`. Help: "Digite como está na sua carteira." |
| "Estado (UF)" **P** | Pub | select, 27 options |
| "Tipo" **P** | Pub | "Pessoa física", "Pessoa jurídica", "Secundária", "Estagiário". An intern CRECI saves normally but does not count as the CRECI needed to publish |
| "Situação" **P** | Pub | "Ativo", "Suspenso", "Cancelado". All three save normally; only "Ativo" counts as the CRECI needed to publish. Help: "Informado por você. Ainda não conferimos com o CRECI." With the check of the CRECI on, only "Informado por você." †: the card says the rest |
| "Foto da carteira" | Priv | `PhotoField`, private variant. With the check on, the help also says "Só a frente. O verso pode ter CPF, RG e o nome dos seus pais." † or, for "Pessoa jurídica", "Envie o certificado de inscrição da empresa." † **[confirmar]** |
| "Imobiliária" | Priv | |
| "Cargo" | Priv | |

Above the form, only with `creci_check` in the answer of the API, the card "Conferência do CRECI": `creci-check.md`. With it null (switch off, or no account of the person in the list) this step, the summary and the texts are the ones of today.

**3. Contato e endereço (`contato`)**

| Field | Visibility | Notes |
|---|---|---|
| "CEP", "Rua", "Número", "Complemento (opcional)", "Bairro", "Cidade", "Estado (UF)" **P** | Priv | CEP numeric, `00000-000`; matching `autocomplete` values |
| "Outros telefones" | Priv | repeatable; "Adicionar telefone". Text: "O celular do seu acesso é alterado em Segurança." |
| "Site" | Priv | `type="url"`; adds `https://` when missing |
| "Redes sociais" | Priv | repeatable: network + address |

The address, which publishing asks for, is in view. "Outros telefones, site e redes sociais (opcional)" † is one closed row that says what is in it, or "Nada ainda"; it is open from the start when any of them is filled, and opens by itself when one is refused.

**4. Atuação (`atuacao`)**

| Field | Visibility | Notes |
|---|---|---|
| "Cidades" **P** | Pub | `TagField` that suggests the cities of Brazil, each name once with its states; any other text is accepted; help: "Se a cidade não estiver na lista, toque em Adicionar." † |
| "Bairros" | Pub | `TagField` |
| "Especialidades" | Pub | one button for each common one †: "Venda", "Locação", "Lançamentos", "Alto padrão", "Primeiro imóvel", "Minha Casa Minha Vida", "Imóveis usados", "Casas em condomínio", "Terrenos e lotes", "Imóveis comerciais", "Imóveis rurais", "Investimento"; and `TagField` "Outra especialidade (opcional)" † for any other |

**5. Apresentação (`apresentacao`)**

| Field | Visibility | Notes |
|---|---|---|
| "Apresentação" | Pub | textarea; character count announced only near the limit |
| "Idiomas" | Pub | `TagField` |
| "Experiência" | Priv | textarea |

"Apresentação" and "Experiência" each have "Melhorar com IA" † under the count, only when the server has the AI for this account (criteria 66 to 72 of `../assistant-chat.md`):

- The button is off while the field is empty, and is 44 px tall on the phone. Under it: "O texto vai para a IA da Anthropic, fora do Brasil. Não inclua documentos nem dados de clientes. Confira antes de salvar." †
- While it works: "Melhorando…" †, also announced. The field goes on taking text. Changed meanwhile, it stays as the person left it: "Você mudou o texto enquanto a IA escrevia. Nada foi trocado." †
- Done: the text changes in the field, "Texto melhorado. Confira antes de salvar." † is announced, and "Desfazer" † appears beside the button. It brings back the text of before, also over what was typed after. When the answer is improved again without a change, that is still what the person wrote. It announces "O texto de antes voltou." † and gives the focus to "Melhorar com IA". Nothing is saved until "Salvar e continuar".
- An error shows under the button, and the field does not change: the texts of criteria 43 and 47, or "Tire o CPF ou o CNPJ do texto e tente de novo." †

**6. Dados bancários (`dados-bancarios`)**

| Field | Visibility | Notes |
|---|---|---|
| "Banco", "Agência", "Conta com dígito", "Tipo de conta" | Priv, masked | "Conta corrente", "Conta poupança" |
| "Tipo de chave Pix" | Priv | "CPF", "CNPJ", "E-mail", "Celular", "Chave aleatória" |
| "Chave Pix" | Priv, masked | keyboard follows the type |

Fields are grouped so that each group has one `VisibilityBadge` in its heading: public group first, private after. The badge is never only a color.

## Why we ask

Shown under each field or group, never behind a tooltip. Changing one of these texts changes an LGPD statement, so it needs Luan's approval.

| Data | Text |
|---|---|
| CPF / CNPJ | "Identifica você como responsável pelos anúncios. Não aparece para o público." |
| Foto da carteira | "Comprova o CRECI informado. Não aparece para o público." |
| Foto da carteira, with the check of the CRECI on | "Comprova o CRECI informado. Nossa equipe só abre quando você pede a conferência. Não aparece para o público." † **[confirmar]** |
| Endereço | "É exigido para publicar imóveis. Não aparece nos anúncios." |
| Telefones | "Para contato sobre a sua conta. Não aparecem para o público." |
| Dados bancários e Pix | "Para registrar onde você recebe suas comissões. Não fazemos cobranças nem transferências com esses dados." |

## New components

- **`SensitiveField`** (document, bank data, Pix key). Saved value shows masked, e.g. "•••.•••.•••-12", with "Mostrar" and "Alterar". "Mostrar" fetches the value, turns into "Ocultar", and hides again on leaving the page; under it: "Cada consulta fica registrada na auditoria." "Alterar" opens an **empty** input with "Cancelar"; the masked text is never edited or sent. Screen readers hear "terminado em 12", not the dots. Reveal failure: "Não foi possível mostrar. Tente de novo."
- **`PhotoField`.** Native file input behind a button "Escolher foto" / "Trocar foto", plus "Remover". Help: "JPG, PNG ou WebP, até 10 MB.". States: "Enviando… {N}%" with `progress`, done, failed: "O envio falhou. Tente de novo.", without an answer: "Não deu para confirmar se a foto foi salva. Confira a foto aqui antes de enviar de novo." † or "… a foto foi removida. Veja se ela ainda aparece aqui antes de repetir." †, wrong type: "Este arquivo não é uma imagem JPG, PNG ou WebP.", HEIC, off at launch: "Fotos HEIC ainda não são aceitas. Envie em JPG, ou tire um print da foto e envie o print." †, too large: "A foto passa de 10 MB. Envie uma versão menor ou um print dela." † The upload saves on its own, and never holds the step: who went on while it runs hears of a failure in a notice that stays, "A foto “foto.jpg” não foi enviada. Para tentar de novo, abra Perfil, etapa Identificação." † (or "etapa CRECI"), with the reason of the server between the two, or "Não deu para confirmar se a foto “foto.jpg” foi salva. Verifique sua conexão e confira em Perfil, etapa Identificação, antes de enviar de novo." † Each upload has its own notice, which leaves when a photo chosen later is saved. "Remover" says a late failure the same way: "A foto de perfil não foi removida. Para tentar de novo, abra Perfil, etapa Identificação." † (or "A foto da carteira … etapa CRECI"), with the reason between the two, or "Não deu para confirmar se a foto de perfil foi removida. Verifique sua conexão e veja se ela ainda aparece em Perfil, etapa Identificação, antes de repetir." † It leaves when the photo is removed or changed by a later request. Private variant: no preview until "Ver foto". An expired signed URL is requested again, silently, once.
- **`TagField`.** Input plus "Adicionar"; Enter also adds, without submitting the form. Each tag is a list item with a remove button, "Remover {tag}". Repeated tag: "{tag} já está na lista." Additions and removals are announced politely; after a removal, focus goes to the input.
- **`StepList`.** `<nav aria-label="Etapas do perfil">` with an `<ol>`; the open step has `aria-current="step"`.

## Layout

- **360 px:** summary, then "Etapa 2 de 6: CRECI" with a button "Ver etapas" (`aria-expanded`) that opens the list inline. One column. Buttons at the end of the form, stacked: "Salvar e continuar", "Voltar", "Fazer depois".
- **≥ lg:** step list on the left (240 px), form on the right (`max-w-2xl`). Short pairs side by side (UF and number, agency and account).

## Saving

- "Salvar e continuar" saves the step and opens the next. On the last: "Salvar e concluir" → `/configuracoes`, toast "Perfil salvo."
- A step saves with empty fields: only the **format** of what was filled is checked. A field needed to publish shows "Necessário para publicar", or, for the address, the text of the group says it once; never a blocking error.
- "Fazer depois" goes to `/`. "Voltar" opens the previous step.
- Leaving a step with unsaved changes asks: "Sair sem salvar?", "As alterações desta etapa serão perdidas.", buttons "Continuar editando" and "Sair sem salvar".
- With the check of the CRECI on, a change that ends it, or takes the request out of the queue, asks before it is saved: "Before losing the check" of `creci-check.md`.

## States

- **Loading:** skeleton of the summary, list and four fields.
- **Empty (first visit):** all steps "Não iniciada", opens step 1. No separate empty screen.
- **Load error:** shared error state: "Não foi possível carregar seu perfil."
- **Save error:** form alert; what was typed stays. Without an answer: "Não deu para confirmar se foi salvo. Toque de novo em Salvar e continuar: se já foi, a tela avisa." †, and a 409 after it says "Estes dados já mudaram, talvez pelo seu próprio envio. Recarregue para ver o que ficou salvo." † **422:** on the field. **409:** shared copy. **429:** shared copy.
- **Unknown `?etapa=`:** opens the first incomplete step.
- **Limit, a lost tap:** without `?etapa=` the page writes the step in the address as soon as it opens, and Next drops a navigation that is still on its way. A tap on another menu item at that very moment may do nothing; the person stays here and taps again, and nothing typed is lost. Seen in tests, on Perfil and in Financeiro opened without a book in the address. By the code, the same can happen in the invoice of a card opened without its month.

## Keyboard and screen readers

- After saving, focus goes to the next step's `h2`; "Etapa salva." is announced politely.
- Links in the publishing summary open the step and focus the field.
- Repeatable groups: adding focuses the new field; removing focuses "Adicionar".
