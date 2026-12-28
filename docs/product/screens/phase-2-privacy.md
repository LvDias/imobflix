# Privacy: merge, export, anonymize

Uses `phase-2-shared.md`. Criteria 11, 69 to 72. Owner and admin only (`customer:manage`); for the others the buttons are not rendered. In an agency, a broker also merges two customers they brought, and there are refusals and an export limit of its own: `phase-4-customer-ownership.md`. They start at "Dados e privacidade", the last section of the customer's record.

## Unir cadastros

Also reached from "Pode ser repetido" and from "documento já cadastrado", with the other person already chosen. A `FormSheet` with 3 steps, `h3` per step.

**1. "Quem é a mesma pessoa?"** `ContactSearch`, without the current customer.

**2. "Qual cadastro fica?"** Radios with the two names, each with "Cadastro atual" or "Outro cadastro", WhatsApp, e-mail, "Primeiro contato em" and number of deals. The current one is selected. Then the sentence "Fica o cadastro atual, de {nome}, {WhatsApp}. O outro cadastro, de {nome}, {WhatsApp}, será descartado.", which changes with the radio: two records often have the same name and WhatsApp. Below, the result for every field, where something changes:

| Situation | Text |
|---|---|
| Only the one that stays has it, or both | the value, "Fica como está" |
| Only the other has it | the value, "Vem do outro cadastro" |
| Different values | the value that stays, and "Será descartado: {valor}" |
| Different RG that looks the same when masked | "Será descartado: RG diferente, com o mesmo final", and the issuer of the other one, if any. Without "com o mesmo final" when the RG is too short to show one |
| Different CPF or CNPJ with the same ending | "É diferente no outro cadastro, com o mesmo final. Assim não dá para unir." |
| Same ending, and the person cannot read documents | "Só comparamos o final. Se os números forem diferentes, o do outro cadastro será descartado."; for CPF or CNPJ, "…, não dá para unir." |

Documents appear masked. ≥ md: table "Dado", "Resultado", "O que acontece". 360 px: a list with the same three parts. Then: "Negócios, linha do tempo, follow-ups, arquivos e etiquetas dos dois ficam juntos.". In an agency, when the two have different people in charge: "**{nome}, responsável pelo cadastro descartado, deixa de ver este cliente.** Continua vendo os negócios de que cuida, mas perde os follow-ups sem negócio, que ficam sem responsável.". It does not appear when nobody loses access: the record that stays has nobody in charge and inherits, or that person brought the customer, or is owner or admin. The skeleton stays until the members answer. If they fail: "**A pessoa responsável pelo cadastro descartado pode deixar de ver este cliente.** Nesse caso, continua vendo…". The confirmation repeats only the first sentence, before "Não dá para desfazer.". Changing the radio redoes the list and says "Resultado atualizado.".

**3. Confirm.** Dialog "Unir {nome A} e {nome B}?", or "Unir os dois cadastros?" when the names are the same. The same sentence, with e-mail and number of deals after each WhatsApp, ending in "deixa de existir como cadastro separado. Não dá para desfazer.", "Unir cadastros". Success: the record that stayed, toast "Cadastros unidos.".

| Refusal | Text |
|---|---|
| Different CPF or CNPJ | "Os documentos são diferentes, então parecem ser pessoas diferentes. Se um deles estiver errado, corrija antes de unir." |
| One buys and the other sells in the same deal | "Os dois estão no mesmo negócio, um comprando e outro vendendo. Ajuste os participantes antes de unir." + link to the deal, when the API names it |
| Changed meanwhile (409) | "Um dos cadastros mudou. Confira o resultado de novo." and back to step 2 |
| Lost answer, both records are still there | "Não deu para confirmar se os cadastros foram unidos. No momento, os dois ainda existem. Confira o resultado antes de repetir." †, and they are compared again |
| Lost answer, one of them is gone | As for a record that is not found: the other tabs forget it, and the page goes to Clientes. It never says "Cadastros unidos.": somebody else may have removed it |
| Lost answer, and nothing could be read in 10 s | "Não deu para confirmar se os cadastros foram unidos. Confira em Clientes antes de repetir." † |

With the referrals on, the result and the dialog also say "Se os dois tiverem quem os indicou, fica a indicação válida mais antiga. Se um indicou o outro, essa indicação é apagada.". For who reads properties, also "Se um indicou um imóvel do outro, essa indicação também é apagada." †.

With `property_match_enabled` (`../property-match.md`, 17), the same two places say "Se os dois tiverem o que procuram preenchido, fica o do cadastro mantido." †.

## Exportar dados

`FormSheet` "Exportar dados de {nome}": "O arquivo reúne os dados desta pessoa que estão nesta conta, inclusive documentos sem máscara. Entregue só a ela." † Then what the file does not even list: "Quando há outra pessoa no negócio, os arquivos dele que não estão no nome desta não entram, nem como lista." †; in an agency, also "O pedido escrito da pessoa, anexado em Pedir para apagar, também não entra." †; with Imóveis on, "O contrato e as vistorias das locações entram só como lista, com o tipo e a data." † and, for who has `property:read`, "Se a pessoa pedir o arquivo, abra e cubra os dados das outras pessoas antes de entregar." † With Imóveis off, only the first sentence, after the download and with the focus, when the file has a rental: nobody can open them there. Limit: whether the files themselves must go waits for the lawyer (`properties.md`, "For the legal review"). Button "Baixar arquivo" / "Preparando…". It downloads `dados-do-cliente.json`, with no name in the file name.

After the download, when the person was referred: "Esta pessoa chegou por indicação. O arquivo diz que a conta sabe quem indicou, mas não traz o nome. Se ela perguntar quem foi, não informe o nome por enquanto: ele é dado de outra pessoa." † **[confirmar]**. When it was a property of theirs: "Um imóvel desta pessoa chegou por indicação. O arquivo diz que a conta sabe quem indicou, mas não traz o nome. Se ela perguntar quem foi, não informe o nome por enquanto: ele é dado de outra pessoa." † **[confirmar]**. The texts typed about it are shown before the download, with the others.

**Before the download**, when something was typed about who referred, with or without a referral today, "Baixar arquivo" prepares the file and does not deliver it: with the focus, "O arquivo não diz quem indicou, mas leva a observação e o motivo da troca como foram escritos. Leia os dois antes de entregar: eles podem trazer o nome dessa pessoa." †, and each text below it, as it is in the file. It names only what is there: "a observação", "o motivo de não valer", "o motivo da troca" and "o motivo da remoção", in the plural for several of one kind; with one text, "como foi escrita" and "Leia antes de entregar: ela pode…"; with three or more, "Leia todos". The button becomes "Baixar mesmo assim" †, and only that press saves the file, without asking the server again; the texts stay on the sheet after it. Closing the sheet or leaving the page delivers nothing and keeps no copy: the next time starts over, and counts as another export. Without a text, the first press downloads. Nothing looks for a name in the texts or cuts them.

Below, "Arquivos desta pessoa": the list with "Abrir", as in the record; the JSON lists them but does not contain them. Text: "A exportação fica registrada na auditoria.".

When `files_of_removed_deals` is above zero, the sheet stays open after the download and says, with focus: "{N} arquivos de negócios removidos não podem ser abertos aqui. Fale com o suporte.", or "1 arquivo de negócio removido não pode ser aberto aqui. Fale com o suporte.".

Failure: "Não foi possível preparar o arquivo. Tente de novo." Closing the sheet during the preparation cancels it.

## Anonimizar

`FormSheet` "Anonimizar {nome}", for when the person asks for their data to be removed. In an agency, for a customer that somebody else brought, "Pedir para apagar" takes its place: `phase-4-erasure-requests.md`.

- "Apaga de vez:" nome, contatos, documentos, endereço, nascimento, anotações, arquivos, dados do interesse e o texto da linha do tempo e dos follow-ups. The place and the note of a visit are text of a follow-up.
- "Continua:" os negócios, com valor, datas e etapa, em nome de "Pessoa removida". "A descrição, o checklist e os comentários também são apagados quando não há outra pessoa no negócio."
- When `GET /contacts/{id}/anonymize` brings deals, two lists with links, each only if it has items: "Nestes negócios há outra pessoa. Textos, arquivos e follow-ups dela ficam; confira se citam quem pediu." † and, for the removed ones, without link, "Estes negócios removidos serão apagados, mesmo com outra pessoa neles.". A deal that left the agency (`has_left`) reads "{título} (saiu da imobiliária)" †, without a link; when all of them left, the title of the list ends with "ficam e podem citar quem pediu." †.
- Always, one sentence: "Negócios de que esta pessoa já saiu não aparecem aqui e podem ainda citar o nome dela.". Then "Confira também se a pessoa está em Clientes ou em Removidos com outro cadastro.": erasing one record does not erase the other. It is linked to the field by `aria-describedby`.
- "Não dá para desfazer. Se a pessoa pediu uma cópia, exporte antes." with the link "Exportar dados".
- Field "Digite {nome} para confirmar". Case, accents and extra spaces do not matter; pasting is allowed. Wrong: "O nome não confere.". The button is never disabled for this; the error appears on submit.
- **In the individual account, a customer who arrived from an agency** (`arrived_from`): the checkbox "O cliente pediu para apagar também na imobiliária", not ticked. Ticked, a request goes to each agency first. The name typed is checked before that, as the API compares it. If one is not sent, nothing is anonymized and the sheet says why, and whether to try again (too many attempts, or a busy server) or untick it. Sent, and then not anonymized: "O pedido à imobiliária já foi enviado. Os dados daqui ainda não foram apagados.", without the second part when the answer was lost; it is not sent again. Who left the page before the answer, or finds the customer gone, reads that the request was sent too. With more than one agency, "Uma das imobiliárias já recebeu o pedido." when only some did.
- Leaving the page and coming back empties the name. "Unir cadastros" goes back to its first step, with nothing typed or chosen.
- Destructive button "Anonimizar" / "Anonimizando…". No second dialog: typing the name is the confirmation. Success: `/clientes`, toast "Dados apagados.".

**Closed deal under 5 years (409).** The form gives way to: "Ainda não é possível anonimizar", "Este cliente participou de um negócio fechado em 22/12/2026. Precisamos guardar estes dados até 22/12/2031.", "Entendi". **[confirmar]** the period with the legal review; until then the text does not cite a law.

**An anonymized record** opened by an old link or from a deal: `h1` "Pessoa removida", text "Os dados foram apagados a pedido, em 22/12/2026.", and only its deals. No editing, no buttons.

## Clientes removidos (`/clientes/removidos`)

For when a person who was removed asks for their data, or asks to erase it, and to bring back who was removed by mistake. Owner and admin only. In Clientes, the link "Clientes removidos" comes after the list and also below the empty states.

- "← Clientes", `h1` "Clientes removidos", "Eles saíram das listas, mas os dados continuam guardados até serem apagados de vez.".
- Search "Buscar por nome ou WhatsApp", whole or part. **What is typed never goes to the address of the page**: it names somebody who may ask to be forgotten. Only `pagina` does. What may be a CPF or CNPJ, even half of one, is not sent: "Aqui não dá para buscar por CPF, CNPJ ou só uma parte do telefone. Digite o telefone inteiro, com o DDD entre parênteses.".
- 20 per page, last removed first. The name is not a link: the record no longer opens. ≥ md: table "Nome", "WhatsApp" ("final 1234"), "Removido em" and the buttons "Exportar dados", "Restaurar" and "Anonimizar". 360 px: cards. The accessible name of each button says the person and the end of the WhatsApp, or the day of the removal when there is none.
- **Empty:** "Nenhum cliente removido", "Quando alguém remover um cliente, ele aparece aqui.". **Nothing found:** "Nenhum cliente removido com esta busca", "Se ele foi unido a outro cadastro, procure em Clientes.", "Limpar busca". **Error:** "Não foi possível carregar os clientes removidos.".
- The two sheets are the ones above, with these differences: anonymizing returns to this list; a 404, also when asking, says "Não encontramos este cliente. Os dados dele podem já ter sido apagados." and the list is read again; the export has no "Arquivos desta pessoa".
- **Restaurar:** `FormSheet` "Restaurar {nome}?", with the focus on the title.
  - "Só faça isto se a pessoa não pediu para sair." † [to confirm with the lawyer] and "O cadastro volta para as listas como estava, com o histórico e as etiquetas.". Brought by somebody else: "Ele volta para quem trouxe o cliente, que recebe um aviso.".
  - With open follow-ups: "{N} follow-ups abertos voltam para a Agenda, {M} já atrasados.", or "1 follow-up aberto volta para a Agenda, já atrasado.".
  - Another customer has the same WhatsApp: "Já existe outro cadastro com o mesmo WhatsApp. Restaurar mesmo assim?", the link to each one, and "Se for a mesma pessoa, depois use “Unir com outro cadastro” na ficha.". It does not stop.
  - Buttons "Restaurar" ("Restaurando…") and "Cancelar". Done: "Cliente restaurado.", with "Abrir ficha"; the focus goes to the next row, or to the `h1`. The last one of a page goes back to the page before.
  - **404:** "Não encontramos este cliente", "Ele pode já ter sido restaurado, ou os dados dele podem ter sido apagados.", "Entendi", and the list is read again. **409 `refused`:** the reason that the API gives. After a request for the whole customer that ended without the document: "Houve um pedido para apagar todos os dados deste cliente, encerrado sem o documento da pessoa. Não dá para restaurar." † [to confirm with the lawyer] **409 `conflict`:** "O cadastro mudou agora, e nada foi restaurado. Toque de novo em Restaurar.". **Lost answer:** "Não deu para confirmar se o cliente foi restaurado. Confira em Clientes antes de tentar de novo.".
- **Brought by somebody else** (`takes_a_request`): "Pedir para apagar" in place of "Anonimizar", with the sheet of `phase-4-erasure-requests.md`. It leaves out "Até lá, o cadastro não pode ser unido nem removido.", and after a lost answer it points to "Pedidos para apagar dados", because the record no longer opens. With such a row on the page, the link "Ver pedidos para apagar dados" comes above the list. While a request for the whole customer is open (`has_open_request`), the row says "Pedido em aberto" in place of this button and of "Restaurar"; focus that was on it goes to the row.

## States

- **Loading** the comparison: skeleton of the table. **Error:** the shared state inside the sheet.
- **403, 429, network:** shared copy in the form alert; nothing was changed.
- **404** (merged or removed meanwhile): shared text, back to the list.
- Empty: `ContactSearch` has its own.

## Keyboard and screen readers

- Each step moves focus to its `h3`. "Voltar" keeps what was chosen.
- In the table, "O que acontece" is text, never only a color.
- The list of what is erased comes before the field, linked to it by `aria-describedby`.
