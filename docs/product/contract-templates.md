# The broker's own contract and authorization templates

First slice. Screen texts marked † were not read by the owner yet; legal doubts are marked [confirmar].

**What it is.** The broker keeps the texts they already use, with fields such as `{comprador}` and `{valor}`. In a deal they choose one, see it filled, review it, and copy or print it.

**What it is not.** Imobflix gives no legal text, signs nothing, sends nothing and never stores the filled text.

## Decisions

| Subject | Decision | Why |
|---|---|---|
| Where it lives | One table, `customers.contract_templates`, in the customers module | It is only used in a deal, and the rules of text, audit, account, erasure and restore that it needs are already there. A module of its own would add a schema, a role and a restore path for one table |
| Who edits | `customer:manage`: owner and admin. In an individual account, the broker | In an agency the text binds the agency |
| Who uses | `customer:read`: owner, admin, broker and assistant. Finance does not | Who opens the deal can fill |
| Where it is filled | In the browser, from what the API already gives this person | The server never receives the filled text, so it cannot store, log or audit it |
| Review | Read only. To change a word, copy it to a text editor, or change the template | A text edited here would be lost or would have to be stored |
| Removing | The row stays, without its name and text | A person may have pasted a filled contract by mistake: what is removed is erased. The row answers a repeated creation |

## Criteria

### The template

1. A template has a name (1 to 80 characters), a kind (`contract` or `authorization`) and a text (1 to 30,000 characters, with line breaks). An account has at most 50.
2. The API is `GET /api/contract-templates` (without the texts), `POST /api/contract-templates`, `GET`, `PUT` and `DELETE /api/contract-templates/{id}`.
3. **Account.** Nobody reads, changes, removes or learns of a template of another account: the answer is 404, as for one that does not exist.
4. **Permission.** Without `customer:read` everything answers 403. Without `customer:manage` creating, changing and removing answer 403.
5. **Two people editing.** `PUT` carries the version that was read. Another version answers 409, and nothing is saved over what the other person wrote.
6. **Lost answer.** `POST` carries `action_id`: the same one answers what was already saved, without a second template, also when two arrive together. `PUT` with an old version and exactly what is already saved answers 200, without a new version or a new audit record.
7. **Audit.** Creating, changing and removing write one record each, `contract_template`, with the kind, and only *that* the name and the text changed. Never the name or the text. Filling, copying and printing are not recorded. Reading a CPF or an RG is, by the reveal that already exists.
8. **Switch.** With `CONTRACT_TEMPLATES_ENABLED` off (in production it comes on), the routes answer 404, `/api/me` says `contract_templates_enabled: false`, and nothing shows in Configurações nor in the deal. What was saved stays.
9. Only the web reaches these routes: the chat and any other channel are refused, as in every route that `channel_routes.rs` does not open.

### Configurações → Modelos de contrato †

10. The row and the page (`/configuracoes/modelos`) are for who has `customer:manage`. The page has "Novo modelo" †, and in each template "Editar", "Duplicar" † and "Remover", with a question before removing.
11. It starts empty. Empty or not, it says: "O texto é seu. O Imobflix não oferece modelo pronto nem confere se o seu serve para o caso. Peça a revisão de quem cuida da parte jurídica." †
12. The form lists the fields, and a tap puts one where the cursor is. It says: "Use os campos no lugar dos dados. Não cole aqui o contrato de um cliente." † A text between braces that is not a field is warned about, by its name, and does not stop saving.
13. "Duplicar" opens a new template with the same kind and text and the name "Cópia de …" †. It is only saved when the person saves.
14. After a 409 the form offers "Recarregar" and says to copy the text first.

### In the deal

15. The row "Contratos e autorizações" † has one button, "Preencher um modelo" †, which opens a sheet: the choice of the template, the protected data, the filled text, "Copiar texto" † and "Imprimir" †. Without templates it says so, and only who may edit gets the way to Configurações. Under the filled text: "Leia tudo antes de usar. O Imobflix não confere se este texto serve para o caso. O texto preenchido não fica guardado no Imobflix." †
16. **Fields.** `{imovel}`, `{valor}`, `{comissao}`, `{data}`; and for each of `comprador`, `outro_comprador` and `vendedor`: the name (`{comprador}`), `{cpf_…}`, `{rg_…}`, `{estado_civil_…}`, `{profissao_…}`, `{endereco_…}`, `{whatsapp_…}` and `{email_…}`. Capital letters, accents and spaces around the name do not matter. Several people of one role come in the order of the deal: "Ana, Bia e Caio".
17. **Missing.** A field without data shows `________ [falta: RG de Caio]` †, on the screen, in the copy and on paper, and the sheet says how many fields are blank, for any reason. An address without one of the six parts that the closing asks for is missing as a whole. No value is ever guessed: no zero, no example, no "não informado". Who was anonymized or left the agency counts as missing.
18. **Protected.** CPF, CNPJ and RG show `________ [não mostrado: CPF de Ana]` † until the person presses "Mostrar" for that number of that customer. That is `POST /api/contacts/{id}/reveals`, with its permission, its limit per hour and its audit. The number lives in the open sheet only: closing it, or leaving the page, forgets it, and so do another template and a change in that customer. Nothing is asked by itself, nor all at once.
19. **A customer that this person may not see in full** (`access: "deal"` in an agency, or a customer that the API refuses) gives only what the deal already shows, the name and the WhatsApp. The rest shows `________ [sem acesso: RG de Caio]` †, and no reveal is offered or asked. The same for who has no `customer:document`, in CPF and RG.
20. **What a person typed is only text.** Names and values are never read as HTML, nor searched for fields: a customer called `{valor}` comes out as `{valor}`, and one called `<b>Ana</b>` with its signs. A name between braces that is not a field stays as it was typed, also `{}`, one broken over two lines and one whose brace is never closed, and the sheet names it: "Este campo não existe e sai como no modelo: {xpto}" †.
21. **Printing.** Only the filled text goes to paper, black on white, over as many pages as it needs, on a phone and on a computer, also with the sheet open and in the dark theme. Where a browser does not print, copying works.
22. If the data of a customer cannot be read, the sheet says so with "Tentar novamente", and copying and printing wait: what failed is not shown as missing. If the chosen template was removed meanwhile, the list is read again without it.

### Address of the property and amounts in words, with `CONTRACT_EXTRA_FIELDS_ENABLED`

Approved by the owner on 2026-12-27, off until his GO. It is all in the browser: no new route, table or migration.

23. **Fields.** "Do negócio" gains `{endereco_imovel}` ("Endereço do imóvel" †), `{valor_extenso}` ("Valor por extenso" †) and `{comissao_extenso}` ("Comissão por extenso" †). They follow criteria 16, 17 and 20. `{valor}` and `{comissao}` go on in figures only: who wants both writes `{valor} ({valor_extenso})`.
24. **Switch.** Off by default, and it only counts with `CONTRACT_TEMPLATES_ENABLED` on. On, `/api/me` says `contract_extra_fields_enabled: true`; off, it leaves it out. While it is off the three fields are not offered, and a template that has them works as one with a name that is not a field: it opens, is saved, filled, copied and printed, the name stays in the text as it was typed, and the form and the sheet name it (criteria 12 and 20). Nothing is asked of the property. On again, the same template is filled, with nothing to change in it.
25. **Address.** Street, number, complement, "Bloco …", "Unidade …", neighborhood, city/state and postal code of the registered property that the deal is linked to, as they are today. "Bloco" and "Unidade" are not repeated when the person already typed them. The name of the condominium and the reference points stay out, and so does the registry number ("matrícula"), which this screen neither asks for nor receives.
26. **Who sees the address.** Who already reads it in the page of the property: the API decides, by `GET /api/properties/{id}`, and the sheet asks it only when the template has the field. It keeps only the parts of the address, and only while it is open.
27. **Missing address.** The field shows `________ [falta: Endereço do imóvel]` †, always the same, without saying why, when: the deal has no registered property, also when it has a development; the property was removed; this person does not see it, or sees only what the team of an agency sees; or one of the six parts of criterion 17 is empty. No part of the address is shown by itself.
28. If the reading of the address fails, criterion 22 holds, with "Não foi possível carregar o endereço do imóvel." †
29. **In words.** Brazilian Portuguese, small letters, from the whole cents that the API gives, from zero to R$ 999.999.999,99, the most that a deal takes. An amount outside that is missing, never written wrong.
    - Zero is "zero real". One is "um real" and "um centavo". Without reais, only the cents.
    - 1.000 is "mil", never "um mil". 100 is "cem", and from 101 to 199 "cento e …".
    - "e" joins hundreds, tens and units, and the reais to the cents. Between groups of three digits it comes only before the last one, when that one is below 100 or a whole hundred: "mil e duzentos", "mil duzentos e trinta e quatro". No commas.
    - Whole millions take "de": "um milhão de reais", "dois milhões de reais", but "um milhão e quinhentos mil reais".
30. Without the amount, or for who does not see the fee, the words are missing as the figures are.

### Life of the data

| Event | What happens |
|---|---|
| Erasure of the account | The rows are erased, by the list of `erase-account.sql` |
| A broker leaves an agency | The templates are of the agency and stay. The broker takes none: they can copy a text while they are in |
| Merging, exporting and erasing a customer | Nothing: a template has no link to a customer. What somebody typed in it is found only by reading it, so the screen asks for fields instead of data |
| "Baixar meus dados" | Not included: it is of the account, as the labels and the stages are |
| `backup.md`, the whole backup | The templates go back to the backup: later ones are lost, and a removed one comes back |
| `restore-after-changes.md` | The templates stay as they are now: a later one is kept, and a removed one stays removed, with its text erased |

## Proof

| Criterion | Test |
|---|---|
| 1, 5, 6, 7 | Use cases and repository in `customers`; `app/src/tests/contract_templates.rs` |
| 3, 4, 8, 9 | `app/src/tests/contract_templates.rs` |
| 10 to 14 | `contract-templates-page.test.tsx` |
| 15 to 20, 22 | `fill-template.test.ts`, `template-sheet.test.tsx`; the row and the switch in `deal-page.test.tsx`, `settings.test.tsx` and `page-permission.test.tsx` |
| 21 | `e2e/contract-templates.spec.ts`, at the width of a phone and of a computer |
| 23 to 28, 30 | `fill-template.test.ts`, `template-sheet.test.tsx`, `contract-templates-page.test.tsx`; the switch in `app/src/tests/contract_templates.rs` and `config.rs` |
| 29 | `amount-in-words.test.ts` |
| Life of the data | `account_closure.rs`, `restore.rs`, `departure_columns.rs`, `postgres_privacy_repository/tests.rs` |

## Open

- [confirmar] Whether filling a contract for the customer asks anything of a broker who is not a lawyer, and whether the notice of criterion 11 is enough.
- [confirmar] What the privacy policy says about the paper and the copy: after them, the data is out of Imobflix.
- Known limit: a field without its opening brace, `comprador}`, stays as it was typed and is not named.
- Known limit: an apartment registered without its unit has the six parts, and its address comes out without the unit. The text asks to read everything before using it.
- Not in this slice: the registry number of the property, the address of a unit of a development, editing the filled text, a file (PDF or Word), sending and signing.
