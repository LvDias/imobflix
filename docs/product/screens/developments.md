# Developments, P7a, P7a2 and P7b: development, floor plans, price list, images, deal

Source: `docs/product/developments.md`, criteria 1 to 32 and 45 to 50, and P7a3, criteria 51 to 61. **P7a and P7a2 approved to build by the product owner on 2026-12-25.** Uses `properties.md` of this folder (list, registering, record, "Fotos", linking a deal) and `phase-2-shared.md` (editing by section, `FormSheet`, 409, common states): **what is not said here is as there.** Every text is new and waits for review; **[confirmar]** as in the spec. Files are not rendered, not even as "em breve", and neither are units and reservations (P7b, criteria 33 to 40) while `DEVELOPMENT_UNITS_ENABLED` is off.

With `DEVELOPMENTS_ENABLED` or `PROPERTIES_ENABLED` off, in an agency, or without `property:read`: no tab, no block in the deal nor on Início, no request, and the address answers as the one of a property does. A deal already linked keeps its link while the flag is off: saving it does not drop the development, and "Ligar a um imóvel" there shows the refusal of the API, which does not name the development.

## Vocabulary

| Concept | Say | Never |
|---|---|---|
| Development | "empreendimento" | "lançamento", which is an entry of Financeiro |
| Developer | "construtora" | "incorporadora", "cliente" |
| Floor plan | "planta" | "tipologia", "modelo" |
| Price list | "tabela de preços", then "tabela" | "espelho" |
| Works | "obra": "Na planta", "Em obras", "Pronto" | "status" |
| Availability | "Disponível", "Poucas unidades", "Indisponível" | "vago", "livre" |

Tab titles: "Empreendimentos · {brand}" in the list, "Empreendimento · {brand}" in the record.

## Formats

- Price: "R$ 596.000,00"; the lowest of a development, "a partir de R$ 596.000,00"; none, "Preço não informado"; prices, but every floor plan "Indisponível", "Nenhuma planta disponível". With an expired list, the lowest price goes on, beside the mark "Tabela vencida".
- Down payment and installment, under the price: "Entrada R$ 60.000,00 · Parcela R$ 2.500,00 por mês". A missing one is left out.
- Ranges: "65 a 116 m²", "2 a 4 quartos"; equal ends, "65 m²", "2 quartos". Delivery: "Entrega em 12/2028".

| Badge | Icon | Tone |
|---|---|---|
| Disponível | `CircleCheck` | success |
| Poucas unidades | `Clock` | warning |
| Indisponível | `CircleOff` | muted |
| Tabela vencida | `TriangleAlert` | warning |

`StatusBadge`, always icon and word.

## 1. List (`/imoveis/empreendimentos`)

**Under the `h1` "Imóveis", the links "Imóveis", "Empreendimentos" and "Aluguéis do mês",** each only where it is on, the last with `customer:document`, as the areas of Financeiro (`aria-current="page"`). The menu goes on with one entry, "Imóveis".

- Header button: "Cadastrar empreendimento" (`Plus`).
- "Buscar por empreendimento ou construtora" (`busca`), "Cidade", "Bairro", "Obra" ("Todas" and the three), "Quartos", "Preço de" / "até". Price needs no purpose here: everything is for sale. "Ordenar": "Alterados por último" (default), "Menor preço", "Entrega mais próxima".
- With bedrooms or price chosen, under the filters: "Quartos e preço valem para a mesma planta." The search refuses a CPF or CNPJ with the text of the list of properties, without the part about the code.
- After a change, polite: "4 empreendimentos encontrados."
- **Cards at every width,** one column at 360 px, two from md, three from xl; the whole card is one link: cover, name (2 lines), developer, "{bairro}, {cidade}", "Em obras · Entrega em 12/2028", "65 a 116 m² · 2 a 4 quartos", lowest price and, when it is so, "Tabela vencida". Without a cover, the icon `Building2` on a muted background, hidden from screen readers.

| State | Content |
|---|---|
| Loading | 6 cards |
| Empty | "Nenhum empreendimento ainda", "Cadastre os lançamentos que você vende, com as plantas e a tabela de preços. Depois, crie o negócio sem digitar tudo de novo.", "Cadastrar empreendimento" |
| Filters | "Nada encontrado com estes filtros", "Limpar filtros" |
| Error | "Não foi possível carregar os empreendimentos." + "Tentar novamente" |

"Lançamentos" is only said in the empty state, because it is the word that the broker looks for.

Below the list: "Empreendimentos removidos".

## 2. Registering (`FormSheet`, `?novo=1`)

1. "Nome do empreendimento". "Informe o nome."
2. "Construtora": input with a `<datalist>` of the ones of the account. Help: "Só o nome da empresa. O contato de quem trabalha lá fica em Clientes." "Informe a construtora."
3. "Categoria principal": the groups of the properties, starting at "Escolha". Each floor plan may have another one.
4. "Estado (UF)", "Cidade", "Bairro", as in `properties.md`.

Under the button: "O resto você completa depois." Success: the new record, focus on the `h1`, toast "Empreendimento cadastrado."

**Same name in the same city:** nothing is saved at the first press. `Alert` with the focus: "**Este empreendimento já está cadastrado?**", the link in a new tab, "Residencial Inventado, Setor Bueno. Construtora Exemplo." The button becomes "Salvar mesmo assim".

**Lost answer** (none, or an error of the server): "Não deu para confirmar se o empreendimento foi cadastrado. Toque de novo em {botão}, sem mudar nada: ele não será cadastrado duas vezes." †, and without any answer "… Verifique sua conexão e toque de novo em…" †. The list is read again. Saving again with nothing changed registers nothing twice.

## 3. Record (`/imoveis/empreendimentos/{id}`)

Order: header, "Falta preencher", "Plantas e preços", "Unidades" (when on), then the closed rows, then "Remover empreendimento". One column at every width, because the plans need the room; "Ir para" as in the property.

**What is offered to a customer every day is in view; the rest is in closed rows,** as in the property (`properties.md`, "Layout"), with "Abrir tudo" and "Fechar tudo", in two groups: "O empreendimento" † ("Imagens", "Arquivos", "Dados do empreendimento", "Localização", "Descrição") and "Acompanhamento" † ("Anotações internas", "Negócios", "Histórico"). Closed, a row says what it has: "12 imagens", "2 arquivos" †, the main category, "Setor Bueno, Goiânia", "Preenchida", "Preenchidas", "2 em andamento", "Última mudança em 20/12/2026", or "Nada ainda"; what did not load or needs somebody comes first, with its mark. "Ir para" and the item "Imagens" of "Falta preencher" open the row they lead to; the other items and the notices open their sheet.

**Header:** "← Empreendimentos"; name; "Construtora Exemplo · Setor Bueno, Goiânia"; "Em obras · Entrega em 12/2028"; the lowest price; "Criar negócio" (without a floor plan).

**Notices of the header,** `Alert`, only for who can edit:

- "Falta o registro de incorporação. Confirme com a construtora antes de oferecer." + "Preencher" **[confirmar]**
- "A entrega prevista já passou. Confirme com a construtora." + "Mudar entrega"

The expired price list is said once, in "Plantas e preços", beside the buttons that solve it. Up here only the lowest price has the mark "Tabela vencida".

**"Falta preencher":** plantas, tabela de preços, obra, entrega, CEP e número, imagens, descrição. The registration is not there: its notice, above, already asks for it. "Nada disso impede usar o empreendimento."

| Section | Fields and texts |
|---|---|
| **"Dados do empreendimento"** | name, developer, category; "Obra" (radios, with "Não informada"); "Entrega prevista": month and year, "Informe o mês e o ano, como 12/2028."; "Registro de incorporação ou do loteamento", help "É o número no Registro de Imóveis. A construtora informa."; "Diferenciais (opcional)" † (three inputs, "Exemplo: piscina aquecida"), in a closed row that says what is in it, open when there is any or when one is refused |
| **"Localização"** | as in the property, without "Bloco", "Unidade" and "Condomínio"; "Pontos de referência (opcional)" † in a closed row, as "Diferenciais" |
| **"Descrição"** | as in the property |
| **"Anotações internas"** | as in the property, with "Não escreva sobre clientes aqui: isto não é apagado quando um cliente é anonimizado." |

**Changing the developer:** "Construtora" here chooses another one. Correcting the name of all: "Mudar o nome em todos" † opens a `ConfirmDialog` with the new name typed: "Mudar “Construtora Exenplo” para “Construtora Exemplo”?", "Muda em todos os empreendimentos dela (3). Os negócios continuam com o texto que já têm.", "Mudar". A name that already exists: "Já existe uma construtora com este nome. Escolha-a na lista." When only removed developments use it: "Já existe uma construtora com este nome, num empreendimento removido." Nothing is joined. Without an answer the name is read again: as typed, it was done; if not, "Não deu para confirmar se o nome da construtora mudou. Confira o nome antes de repetir." †

### "Plantas e preços"

**Above the plans, the price list in force,** one line and its buttons:

| Case | Text |
|---|---|
| With an end | "Tabela de 01/01/2027 a 31/01/2027" |
| Without an end | "Tabela de 01/01/2027, sem data para acabar" |
| Expired | "Tabela vencida em 31/01/2027. Confirme com a construtora.", an `Alert` that everybody reads, never folded |
| Another waiting | under it, "Nova tabela a partir de 01/02/2027." + "Ver" |
| Only one waiting | "A primeira tabela vale a partir de 01/02/2027." + "Ver". The plans say "Preço não informado" |
| None | "Nenhuma tabela de preços." |
| No floor plan yet | "Cadastre uma planta para informar os preços.", without "Nova tabela" |

Buttons: "Nova tabela" (`outline`), "Importar planilha" † (where "Nova tabela" is), "Corrigir tabela", "Todas as tabelas (4)". Once there is a list, `text-sm`: "Valores cadastrados nesta conta. Confirme com a construtora antes de oferecer. O saldo pode ser corrigido até a entrega." **[confirmar]**

**The plans,** `<ul>`, by bedrooms, then area: image, name (`h3`), "65 m² · 2 quartos · 1 vaga", price with down payment and installment, badge of availability, "Conferido em 25/12/2026". Without a price in the list in force: "Preço não informado" + "Informar preço", which opens "Corrigir tabela" at that field. Buttons in sight: "Criar negócio", "Enviar no WhatsApp" † (below) and "Mais ações", which opens "Simular parcelas" † (with a price), "Conferi agora", "Editar", "Imagens (2)" and "Remover" under it; each with the name of the plan for screen readers. Who only reads has "Simular parcelas" and "Imagens (2)" in sight, when there is a price and any image. They wrap at 320 and 360 px, each 44 px high, never in a row that scrolls. Empty: "Nenhuma planta ainda." + "Adicionar planta".

- **"Adicionar planta" / "Editar planta",** `FormSheet`: "Nome da planta" (help "Exemplo: 2 quartos com suíte. Use o tipo, não o número da unidade." †), "Categoria" (starts at the one of the development), the fields of that category, "Disponibilidade" (radios; a new one starts at "Disponível"). No price here: "O preço fica na tabela." Same name: "Já existe uma planta com este nome." Toasts "Planta adicionada." and "Planta salva."
- **"Enviar no WhatsApp"** † (`outline`, new tab, with the name of the plan for screen readers): as the one of the property (`properties.md`), a link to WhatsApp with the text ready and no number. Nothing is recorded, and nothing here says that it was sent. One line for each: category, bedrooms, name of the development, district and city; suites, rooms and parking spaces; one area (of the whole land for lote, terreno and rural, with its unit); "Na planta", "Em obras" or "Pronto"; "Preço a confirmar com a construtora: R$ 596.000,00." †; "Registro do empreendimento: R-1 da matrícula 100." †; and who sends it, "Ana Exemplo, CRECI-GO 00000.", from their own profile. What is empty is left out.
  - **Never in the text:** the developer; the name of the plan, which is typed and may have the number of a unit; the address and reference points; down payment and installment, which need what the screen says beside them; the delivery; differentials, description, notes and captions; availability, day of the check, days of the price list and what is missing. The list is closed: a new field stays out until somebody adds it (`features/properties/developments/text-to-send.ts`).
  - **Only a plan that is not "Indisponível",** for whoever sees the development. Without a price, the text says nothing of price. **With an expired list the price stays out,** as in "Criar negócio". The day of São Paulo is looked at again when it turns, with nobody touching the page, and also when the button is touched and when the person comes back to the page: a list that ended, or was followed by the next one, with the page open does not leave its price in the text, nor in the address that is copied with a long press or dragged. Limits: the day is the one of the device; after a computer sleeps through the turn, the page may take up to a minute to look; and an address copied or dragged before the turn keeps the price.
  - **Notices, once above the plans,** because they are the same for all, under "Antes de enviar uma planta no WhatsApp" †, and read with each button by a screen reader. They never stop it: "O texto vai sem o registro de incorporação, que falta no cadastro. Confirme com a construtora antes de enviar." †, "O texto vai sem o preço, porque a tabela venceu em 31/01/2027. Confirme com a construtora antes de enviar." †, or "O texto vai sem o preço, porque uma tabela nova começou em 01/02/2027. Atualize a página para usar os preços dela." †, and the ones of the CRECI, as in the property. With nothing to say, or with every plan "Indisponível", they are not there. Until the profile is read the button is disabled.
  - **Limit:** the name of the development, the district and the registration are typed by hand, and go as they are; each line ends with one period, also when what was typed already had one.
  - **[confirmar]** with the lawyer, as in the property: whether sending a plan to one person is advertising. If it is, a missing registration stops the sending.
- **"Conferi agora"** saves at once: toast "Conferência de hoje anotada." Without an answer, a notice that stays, "Não deu para confirmar se a conferência da planta “{nome}” foi anotada. Confira as plantas antes de repetir." †, and the development is read again; the same for "a planta “{nome}” foi removida" † and, in "Todas as tabelas", "a tabela de {data} foi removida. Confira as tabelas antes de repetir." † The focus stays. Changing the availability also renews the day.
- **"Remover",** for who may remove the development, `ConfirmDialog`: "Remover a planta {nome}?", "Ela sai também da tabela atual, e as imagens dela são apagadas. Os negócios ligados continuam com o texto que já têm. Não é possível restaurar." Toast "Planta removida." Focus on the next one or on the heading.
- At 100: "Este empreendimento já tem o máximo de plantas."
- Who only reads sees everything, without buttons of change.

### "Nova tabela" and "Corrigir tabela"

One `FormSheet`, wider from lg.

1. "Vale a partir de" (required, empty) and "Vale até (opcional)", help "O último dia ainda vale."
2. One `fieldset` for each floor plan, with its name and features in the legend: "Preço", "Entrada (opcional)", "Parcela por mês (opcional)". One below the other, side by side from lg. "Indisponível" is said in the legend.
3. A new list starts with the values of the last one, and says which: "Os valores vieram da tabela de 01/01/2027. Mude o que mudou." With another one waiting, they come from the one that waits: "Os valores vieram da tabela que começa em 01/02/2027. Mude o que mudou." A changed price says under it "Antes: R$ 596.000,00", tied to the field by `aria-describedby`, as its error is.
4. Above the button, always visible: "Mudaram 3 preços. 1 planta sem preço.", "Mudou 1 preço. 2 plantas sem preço." or "Nenhum preço mudou.", the part of the plans only when there is any. With the text of the browser at 200% on a phone it is only at the end of the form, because the two buttons already take much of the screen. At the end of the form, "Os negócios já criados não mudam."

| Problem | Text |
|---|---|
| No first day | "Informe a partir de quando a tabela vale." |
| End before the start | "O último dia não pode ser antes do primeiro." |
| No price at all | "Informe o preço de pelo menos uma planta." |
| Price above the limit, typed or adjusted | "Informe um valor maior que zero, até R$ 999.999.999,99." |
| Down payment or installment above it | "Informe um valor de zero até R$ 999.999.999,99." |
| Down payment above the price | "A entrada não pode passar do preço." |
| Down payment or installment alone | "Informe também o preço." |
| Same first day of another | "Já existe uma tabela que começa em 01/02/2027. Corrija aquela." |

- "Salvar tabela". Toast: "Tabela salva. Vale desde 01/01/2027." or, in the future, "Tabela salva. Ela entra em 01/02/2027." With a last day that already passed: "Tabela salva. Ela já venceu em 31/01/2027." With a first day before the one in force: "Tabela salva em Todas as tabelas."
- With errors, the focus goes to the first field with one; with no price at all, to the first "Preço".
- **409,** the list or the plans changed elsewhere: the shared pattern. After "Recarregar", a new plan appears without a price and what was typed in the others stays.
- Lost answer with the sheet closed: "Não deu para confirmar se a tabela foi salva. Confira em Plantas e preços antes de digitar de novo."
- "Corrigir tabela" has the same fields, for the list in force, and says "Use para consertar um erro ou pôr o preço de uma planta nova. Se a construtora mudou os preços, crie uma nova tabela." "Corrigir" is on each one of "Todas as tabelas" too.
- Emptying a price: "Esta planta fica sem preço nesta tabela.", polite.

### "Reajustar por percentual" (P7a3, every text †)

In "Nova tabela", under the days, a line that opens (`Fold`), closed at first: "Suba ou baixe vários preços de uma vez. Você confere antes de salvar." Only when the last list has a price.

1. "Reajuste (%)", help "Exemplo: 3. Para diminuir, use o sinal de menos. Cada valor é arredondado para o centavo mais próximo."
2. "Reajustar também a entrada e a parcela" (tick, empty), hint "Sem marcar, elas ficam como estão."
3. "Plantas", one tick for each one with a price, all ticked; "Desmarcar todas" / "Marcar todas". Under the name, side by side (one under the other when they do not fit), "Antes: R$ 596.000,00" and "Depois: R$ 613.880,00", and the same for "Entrada" and "Parcela" when they are included. "Depois" only for a ticked one, with a percentage that is accepted.
4. "Aplicar nos preços" closes the line, gives it the focus and says, polite: "Reajuste de 3% aplicado em 5 plantas. Falta salvar a tabela. Confira com a tabela da construtora antes de salvar." † **[confirmar]**, with "Desfazer reajuste" beside it. Over prices already adjusted: "Reajuste de 3% aplicado sobre o anterior em 5 plantas. …", or "Reajuste de 3% aplicado em 5 plantas, em 2 sobre o anterior. …" when only some were. Undone: "Último reajuste desfeito." After "Recarregar" of a 409, in the same place and only when a value was taken back: "A tabela mudou e o reajuste foi desfeito. Confira os preços antes de aplicar de novo." †

| Problem | Text |
|---|---|
| Not a percentage | "Use até 4 casas decimais, como 4,82." |
| Zero | "Com 0%, os preços não mudam." |
| -100% or less | "A redução precisa ser menor que 100%." |
| Above 100% | "O reajuste vai até 100%." |
| No floor plan | "Escolha pelo menos uma planta." |

Problems show after the first press of "Aplicar nos preços", with the focus on what has to change.

### "Simular parcelas" (P7a3, every text †)

`FormSheet` "Simular parcelas: {planta}", with nothing to save.

- "Preço na tabela: R$ 596.000,00" and "Tabela de 01/01/2027 a 31/01/2027". Expired: "Tabela vencida em 31/01/2027. Confirme com a construtora." When the next one started with the page open: "Uma tabela nova começou em 01/02/2027. Atualize a página para usar os preços dela."
- When the plan loses its price, or is removed, with the sheet open, only "Esta planta não tem mais preço na tabela." takes the place of the price, the form and the result. Another price, down payment or installment in the list starts the form over.
- "Entrada (opcional)" and "Parcela por mês (opcional)" start with the ones of the list; "Quantas parcelas" starts empty. Help of the installment: "Vazia, o que falta é dividido pelas parcelas." Button "Simular"; Enter does the same.
- Result, polite: "Entrada", "Parcelas" ("36 de R$ 2.500,00", or "2 de R$ 33,33 e a última de R$ 33,34"), "Total das parcelas" and "Saldo a pagar", and with them "Sem juros nem correção." † Changing a field takes the result away.
- Always at the end: "É só uma simulação, sem juros nem correção. O que vale é a tabela da construtora: confirme com ela os valores e como o saldo é pago. Nada aqui é salvo nem enviado." **[confirmar]**

| Problem | Text |
|---|---|
| How many | "Informe de 1 a 600 parcelas." |
| Down payment above the price | "A entrada não pode passar do preço." |
| Installment of zero | "Informe um valor maior que zero ou deixe vazio." |
| More than what is left | "As parcelas não cabem no que falta pagar. Mude a entrada, a quantidade ou o valor." |

### "Importar planilha" (P7a2, every text †)

One `FormSheet`, in steps, each with its heading, which takes the focus, "Continuar" and "Voltar". It ends in the form of "Nova tabela".

1. **"Escolha o arquivo".** "Planilha da construtora em XLSX ou CSV, até 5 MB. PDF não: esse ainda é digitado." "O arquivo é lido aqui no seu navegador. Ele não é enviado nem guardado." "Se a planilha usa fórmulas, abra e salve no Excel antes de importar." Button "Escolher arquivo"; polite "Lendo a planilha…"; "Cancelar" stops it.
2. **"Qual aba tem os preços?"** only with more than one. A hidden one: "{nome} (oculta no Excel)".
3. **"O que há em cada coluna?"** The first 20 rows, in a region that scrolls by the keyboard, with the letters and the numbers of the spreadsheet. "Linha dos títulos" (or "Sem títulos"), "Planta" (help "O tipo, e não o número da unidade."), "Preço", "Entrada (opcional)", "Parcela por mês (opcional)" (both start at "Não usar"). Nothing is chosen beforehand. With something hidden: "A planilha tem partes ocultas no Excel. Confira se não são preços antigos."
   - **"Como estão os preços nesta planilha?",** a step of its own, only when an amount of the connected columns is text with three digits after its only separator, which can be read in two ways. "Quanto é 596.000?", with an example of the spreadsheet: "596.000 é R$ 596.000,00" and "596.000 é R$ 596,00". Nothing chosen; "Escolha como ler os preços." Help: "A resposta vale para todos os valores escritos assim." "596.000,00" and "596,00" are never asked about. In step 6 the question stays above the prices, with the answer: "Trocar a resposta refaz os valores que você ainda não mudou."
4. **"Qual é a planta de cada linha?"** One choice for each different text of the column, with its rows and prices: "Linhas 5 e 6: R$ 800.000,00 a R$ 850.000,00." The options are "Não usar" and the floor plans. The same name comes chosen and says "Sugestão pelo nome igual. Confira." until it is changed. "Uma planta que falta aqui precisa ser cadastrada antes no empreendimento. Nenhuma é criada pela planilha." Rows without any value: "Sem nenhum valor, de fora: linhas 3 e 9."
5. **"Qual preço vale para a planta?"** only for the ones with more than one price: "O menor: R$ …", "O maior: R$ …", each with its rows, and "Deixar vazio e digitar". Nothing chosen.
6. **"Confira antes de salvar":** the form, with "Os valores vieram da planilha, e nada foi salvo ainda. O que ela não trouxe ficou vazio." Each floor plan says under its name where the price came from and what was not understood:

| Case | Text |
|---|---|
| Where it came from | "Preço da planilha, linhas 3 e 4." |
| Nothing for this one | "A planilha não trouxe preço para esta planta." |
| Prices that differ, none chosen | "A planilha tem 3 preços diferentes para esta planta. Digite o certo." |
| Down payment or installment that differs in the rows of the price | "A entrada muda entre estas linhas. Digite a certa." |
| Rounded, a number of the spreadsheet with more than two decimals | "Linha 14: arredondado para R$ 531.029,93.", "Linha 14, entrada: …"; only of the amounts that were used |
| A row | "Linha 14: sem valor.", "Linha 14: o valor tem mais de duas casas. Digite o preço certo." (a text; "o valor certo" in the other columns), "Linha 14: o valor pode ser lido de duas formas.", "Linha 14: o valor não serve como preço.", "Linha 14: fórmula sem resultado.", "Linha 14: entrada maior que o preço.", "Linha 14, parcela: …"; five, and then "Mais 3 avisos como estes." |

| Problem | Text |
|---|---|
| Above 5 MB | "O arquivo passa de 5 MB." |
| Type | "Escolha uma planilha XLSX ou CSV." |
| Password or old Excel | "Este arquivo tem senha ou está no formato antigo do Excel. Salve como XLSX, sem senha." |
| Macros | "Arquivos com macros não são aceitos. Salve como XLSX." |
| Too many rows, columns or bytes inside | "A planilha é grande demais. Deixe só a tabela de preços e tente de novo." |
| Damaged or too slow | "Não foi possível ler este arquivo. Tente salvar de novo no Excel, ou digite a tabela." |
| Nothing in it | "Esta aba não tem dados." |
| Old browser | "Atualize o navegador para importar. Digitar continua funcionando." |
| Column of the price without values | "Esta coluna não tem valores depois dos títulos." |
| More than 200 different floor plans | "Esta coluna tem 312 textos diferentes. Escolha a que diz o tipo da planta, e não a unidade." |

- Closing from step 2 on asks first. Leaving the page drops the spreadsheet: on the way back, "A planilha foi fechada quando você saiu da página. Escolha o arquivo de novo." The form of step 6 stays, as any typed text.
- A hidden row says so wherever it is named: "linhas 4 e 9 (oculta)".
- "Voltar" to the columns reads the file again, because the other columns already left the memory, and keeps the five choices. "Voltar" in step 6 goes to the last step with its choices. When something was changed in step 6, it asks first: "Descartar o que você mudou aqui?", "As datas e os preços que você digitou serão perdidos. As escolhas da planilha continuam."
- Who leaves the page in step 6 and comes back still has the prices, but not the spreadsheet. "Voltar" then always asks: "Descartar estes preços?", "A planilha foi fechada quando você saiu da página. Para voltar, será preciso escolher o arquivo de novo." †
- Closing asks also while the last list is read for step 6, and when that reading fails.
- A long name is cut at 80 characters, and breaks at 320 px.
- **409** in step 6: the values of the spreadsheet stay, also one equal to the price of before.

**"Todas as tabelas",** `Sheet`, each with "Corrigir": the one in force is marked "Em vigor" or "Vencida", the others newest first, "01/12/2026 a 31/12/2026", who saved and when; opened, the prices of each plan, and "Alterações" with old and new values: "2 quartos com suíte: R$ 590.000,00 → R$ 596.000,00". Read "de … para …". "Carregar mais". A list that did not start yet comes first, under "Ainda não começou", with "Remover" too: "Remover a tabela de 01/02/2027?", "Ela ainda não começou. A atual continua.", or only "Ela ainda não começou." when it is the only one. Toast "Tabela removida." The focus goes to the next list, or to the title of the sheet when none is left.

### "Imagens"

"Fotos" of the property with these differences:

- Button "Adicionar imagens"; help "Fotos e perspectivas do empreendimento. JPG, PNG ou WebP, até 20 MB cada. Até 40 imagens. A primeira é a capa." and "Diga na legenda quando for perspectiva ou imagem ilustrativa." **[confirmar]**
- **"Imagens da planta {nome}",** `Sheet` opened from the plan, up to 5: "O desenho da planta e fotos dela. A primeira aparece na lista." The preparation keeps the drawing readable. Pressing an image opens it whole, in a new tab.
- Alternative text: the caption; without it, "Imagem 2 de Residencial Inventado" or "Planta 2 quartos com suíte, imagem 1".
- Closing the sheet of a plan while it sends asks "Parar o envio das imagens?" †, with the words of the property. "Imagens" in "Falta preencher" leads to "Adicionar imagens", with no sheet.
- Caption: "Não escreva nome, telefone nem o número da unidade." †
- "Já são 40 imagens neste empreendimento. Remova alguma antes de enviar outra." and "Já são 5 imagens nesta planta. Remova alguma antes de enviar outra."

### "Arquivos" †

The block of the files of a property ("Arquivos" in `properties.md`), with the same rows, "Abrir", "Remover", preview, progress and messages. What is different:

- **"Tipo do documento":** "Book" †, "Tabela de preços" †, "Memorial descritivo" †, "Outro" †.
- Before the field, only for who may send: "Só material da construtora. Proposta, contrato e documento de cliente ficam no cadastro dele ou no negócio." †, "Se enviou um por engano, remova aqui: apagar o cliente não apaga este arquivo." † and "A tabela em PDF não muda os preços daqui: eles ficam em Plantas e preços." †
- Who only reads sees the list, the previews and "Abrir". Empty: "Nenhum arquivo."
- "Já são 50 arquivos neste empreendimento. Remova algum antes de enviar outro." † and "Este empreendimento foi removido e não recebe mais arquivos." †

### "Negócios", history, removing

- **"Negócios":** the block of the property, with the floor plan in each row, "Planta removida" † or "Planta não escolhida". Only the ones that the person may see, also in every count. Empty: "Nenhum negócio com este empreendimento." + "Criar negócio".
- **"Histórico":** creation, data changed (only the name of the section), plans added, changed and removed, price lists, removal and restoration.
- **"Remover empreendimento",** for the titular, admins and who registered it: "Remover {nome}?", "Ele sai da lista com as plantas, as tabelas, as imagens e os arquivos. Você pode restaurar depois em Empreendimentos removidos. Se algum arquivo tem dados de cliente, remova o arquivo antes: apagar o cliente não o apaga." † Always: "Os negócios ligados continuam, com o texto que já têm.", without a number, because there may be deals that the person does not see. Toast "Empreendimento removido."

**States:** 404, "Não encontramos este empreendimento", "Ele pode ter sido removido.", "Ver empreendimentos". 403, "Acesso não permitido", "Você não tem permissão para ver este empreendimento." What was read leaves the memory as in the property. Error: "Não foi possível carregar este empreendimento." Images, deals and history fail alone.

**"Empreendimentos removidos"** (`/imoveis/empreendimentos/removidos`): as "Imóveis removidos". "Nenhum empreendimento removido". Toast "Empreendimento restaurado." with "Abrir".

### "Unidades" (P7b, every text †)

After "Plantas e preços". Under the title, always: "A situação oficial é a da construtora." Header button: "Adicionar unidade", only with a floor plan; without one, "Cadastre uma planta para adicionar unidades."

- **One card per unit,** 20 per page, the ones with a reservation first, by its end, so no answer waits on a later page: "Bloco A · Unidade 101", floor and floor plan, its price ("Preço da planta" when it has none of its own), and the badge: "Disponível" with "Conferida em 27/12/2026", "Reservada" with "Até 05/01/2027 às 14:00", "Reserva vencida" with "Venceu em 05/01/2027 às 14:00", "Vendida". When the deal ended first: "O negócio desta reserva não está mais aberto."
- **The action that the situation asks for is a button,** and the others are in "Mais ações": available, "Marcar como conferida hoje"; reserved, "Ver negócio" (only who sees it); expired or without an open deal, "Renovar" (only with the deal open), "Liberar" and "Marcar como vendida"; sold, "Desfazer venda". Always there: "Editar", "Histórico", "Remover".
- **A reservation starts in the deal,** where the customer is. The unit says "Para reservar, abra o negócio e escolha esta unidade."
- "Adicionar unidade": "Bloco ou torre (se tiver)", "Número da unidade", "Andar (se tiver)", "Planta", "Preço só desta unidade (se tiver)". Help of the number: "Não escreva o nome do cliente." Repeated: "Já existe uma unidade com este bloco e número." Another floor plan, with the unit in an open deal: "Um negócio aberto está com esta unidade. Tire a unidade do negócio antes de trocar a planta."
- "Liberar": "Liberar a reserva?", "A unidade volta a ficar disponível aqui. Avise a construtora." "Marcar como vendida": "Marcar a unidade como vendida?", "Vale para venda feita por você ou por outra pessoa." With a reservation in force: "Esta unidade está reservada. Libere a reserva antes de marcar como vendida." "Renovar" and "Liberar" do not show when the deal is open and the person does not see it.
- "Remover": "Remover a unidade?", "Dá para restaurar em Unidades removidas." Below the list, "Unidades removidas", with "Restaurar", or "Nenhuma unidade removida."
- Notices after each one: "Unidade adicionada.", "Unidade salva.", "Conferência de hoje anotada.", "Reserva renovada.", "Reserva liberada.", "Unidade marcada como vendida.", "Venda desfeita.", "Unidade removida.", "Unidade restaurada."
- "Histórico": day, time, what changed and who; whoever left has no name. A renewal says both ends.

| State | Content |
|---|---|
| Empty | "Nenhuma unidade ainda", "Cadastre só as unidades que você está negociando." |
| Error | "Não foi possível carregar as unidades." + "Tentar novamente" |
| 409 | "Esta unidade acabou de ser reservada.", "O negócio desta reserva foi fechado. Marque a unidade como vendida ou libere a reserva antes." or the shared one, and the list is read again |

| Badge | Icon | Tone |
|---|---|---|
| Disponível | `CircleCheck` | success |
| Reservada | `Clock` | warning |
| Reserva vencida | `TriangleAlert` | warning |
| Vendida | `CircleOff` | muted |

## 4. In the deal

### "Unidade" (P7b, every text †)

Inside "Imóvel e valores", under the floor plan, only with one linked:

- Without a unit: "Unidade não escolhida." and "Escolher unidade", a sheet with radios of the units of that floor plan, each with its situation, and "Nenhuma": "Salvar". A sold one cannot be chosen. A floor plan without units: "Nenhuma unidade nesta planta. Cadastre em Unidades, na página do empreendimento."
- **Limit accepted:** the sheet has no search and reads every unit of the floor plan, 100 at a time, because only the ones that the broker is working on are typed. With hundreds in one floor plan it gets long and slow, and then it needs a search and pages.
- With one: its name, the situation, and by it "Reservar" (available or with a reservation that ended), "Renovar" and "Liberar" (reserved for this deal), or "Reservada para outro negócio." with nothing about it. "Trocar unidade" goes on there. Removed: "A unidade ligada foi removida."
- **"Reservar unidade":** "Isto não reserva na construtora. Registre aqui depois que ela confirmar.", "Reservada até": day and time, empty. "Informe o dia e a hora.", "Escolha um dia e uma hora que ainda não passaram." Without the registration of the development, a checkbox: "O registro de incorporação não foi informado. Já conferi com a construtora que a unidade pode ser reservada." **[confirmar]** Toast "Reserva registrada."
- **"Renovar reserva":** the same field and "Hoje vale até 05/01/2027 às 14:00."
- Changing the unit of a deal with a reservation: "A reserva da unidade anterior continua até alguém liberar."
- **Closing:** when the unit is reserved for another deal, "Esta unidade está reservada para outro negócio." It does not block. The toast then has "Ver empreendimento"; the closed deal shows "Marcar como vendida" beside its unit.

### "Imóvel e valores"

- **Not linked:** "Ligar a um imóvel" and "Ligar a um empreendimento", beside it, and under it at 320 and 360 px.
- **Linked:** "Empreendimento cadastrado": name as link, developer, floor plan or "Planta não escolhida" + "Escolher planta"; "Trocar" and "Desligar". The sentence of today: "Estes dados são do negócio. Mudar o empreendimento depois não muda aqui."
- **The unit,** in every deal with a development, under it: "Escreva o número da unidade na descrição, não no título." † Also in the help of "Título" while the deal has one, before the request not to write the name of a person (`phase-2-deal.md`).
- **The price of today,** only in an open deal with a floor plan: "Na tabela atual: R$ 610.000,00." when it differs from the value of the deal. Expired: "Na última tabela: R$ 596.000,00, vencida em 31/01/2027." Nothing changes by itself.
- Removed: "O empreendimento ligado foi removido." Only the plan: "A planta ligada foi removida." + "Escolher planta".

### Sheet "Ligar a um empreendimento"

1. "Buscar por empreendimento ou construtora", 5 results: name, developer, neighborhood, lowest price. Last item: "Cadastrar empreendimento", in a new tab. "Nenhum empreendimento encontrado."
2. **"Planta",** radios: each with features, price and availability, and last "Ainda não sei". Nothing chosen: "Escolha a planta ou Ainda não sei."; while they load, "Espere as plantas carregarem." †, and when they fail, "Para continuar, é preciso carregar as plantas." † An unavailable one can be chosen: "Esta planta está marcada como Indisponível. Confirme com a construtora."
3. **"O que muda no negócio",** as in the property: title, "Empreendimento", "Planta", "Uso", "Tipo" and the value.
   - Value empty and price in force: "Valor: R$ 596.000,00".
   - Value empty and list expired: "O valor não foi preenchido: a tabela venceu em 31/01/2027. O último preço era R$ 596.000,00."
   - Value filled and different: "O valor do negócio continua R$ 590.000,00. Na tabela, a planta está por R$ 596.000,00."
4. "Ligar empreendimento". Toast "Empreendimento ligado ao negócio." With "Ainda não sei", the plan typed in the deal stays, the name copied from the plan it had goes ("Planta: “3 quartos” → não informado"), and the title is only the name of the development.

"Escolher planta" opens the sheet at step 2, with its own name as the title and "Salvar". If that development is refused, the search comes back, and "Escolher outro" with it. **"Desligar":** "Desligar este empreendimento?", "O título e os valores continuam no negócio." Toast "Empreendimento desligado."

### "Criar negócio"

The sheet of the property, with development and floor plan fixed at the top. "Valor" is filled only from a price in force; from an expired one it is empty, with the sentence of 3. Unavailable: the sentence of 2.

Without a floor plan, the sheet says in its place: "Planta não escolhida. Você pode escolher depois, no negócio." † There it is "Escolher planta". The lists and the deal keep only "Planta não escolhida". Without a price to show and with an expired list, under "Valor": "Tabela vencida em 31/01/2027. Confirme com a construtora."

**Closing:** under "Valor de venda", the price of today, as in the page of the deal: "Na última tabela: R$ 596.000,00, vencida em 31/01/2027." or "Na tabela atual: R$ 610.000,00." It only tells: the price may have been agreed before, and nothing stops the closing. Nothing asks about an owner. The toast has "Ver empreendimento" in the place of "Ver imóvel", and nothing is offered there: the availability is of the developer.

## 5. Início, Auditoria and privacy

- **"Tabelas de preços vencendo ou vencidas" (n),** after the authorizations, the first 5: name as link, "Vence em 31/01/2027" or "Venceu em 31/01/2027". From 5 days before the last day; it leaves with a newer list. "Ver empreendimentos" †, or "Ver empreendimentos (mais 4)" †, opens the whole list, which marks only the ones that ended. Loading and failing show nothing.
- **"Reservas para responder" (n)** (P7b, †), after the price lists, the first 5: name of the unit and of the development as link, "Vence em 05/01/2027 às 14:00", "Venceu em 05/01/2027 às 14:00" or "O negócio desta reserva não está mais aberto." From 24 hours before the end until somebody answers. Never the customer.
- **Auditoria:** "Empreendimento", "Construtora", "Planta", "Unidade", "Reserva", "Tabela de preços", "Arquivo de empreendimento" † and "Imagem de empreendimento", also for the image of a floor plan. A new order of the images shows as a change of the development or of the floor plan.
- **Anonimizar** (P7b, †): "Unidades que saem do negócio (n)", with the name of each unit and of its development, and "Reservas que perdem o negócio: 2." In P7a, no new block. A development is not the person's, and the deal keeps the copied text as today. **Exportar dados** says "Os negócios vão com o empreendimento e a planta." †, and in P7b "Os negócios vão com o empreendimento, a planta, a unidade e as reservas deles." † The developer is not in that file. The private notes of a development never go in it.

## Keyboard and screen readers

- As in `properties.md`. After saving a price list, focus on "Corrigir tabela"; when the only list did not start yet, on "Ver" of its line; saved from "Todas as tabelas", on its "Corrigir" there. After a plan, on its heading.
- In the price list, Tab goes price, down payment, installment, and then the next plan. Enter saves only on the button: in a long form it would save half of it.
- The count above the button is polite and waits for the typing to stop.
- 320x256: the sheet scrolls whole, and its footer does not cover the field with the focus.

**New components:** `DevelopmentSearch` (copies `PropertySearch`) and the form of the price list. The rest exists.

## Gaps

| # | Gap | Recommendation | Who |
|---|---|---|---|
| 1 | Which price list is in force, expired or waiting | The API says it, with the day of São Paulo: the screen never compares dates to choose a price. "Enviar no WhatsApp" compares them only to leave one out | Forja |
| 2 | Lowest price and ranges | They come calculated, in the list and in the record | Forja |
| 3 | A plan removed or added while the price list is being typed | 409 with the new version, and the screen keeps the values by the id of the plan | Forja |
| 4 | Photos of three kinds of record | The same answer and the same routes in shape, so that `PhotosSection` serves the three | Forja |
| 5 | Installment with intermediate payments and keys | Out of P7a and of the simulation of P7a3, where they are in the balance; whoever needs it writes in "Anotações internas" | Maestro |
| 6 | "Construtora" for who sells and who builds | One field; two only if somebody needs both | Product owner |

**Known limits,** to be measured on a phone before anything changes:

- A development with 100 floor plans, the most there may be, draws them all at once, each with its buttons.
- "Nova tabela" and "Corrigir tabela" draw every plan too, three fields each, and count the filled ones again at each key.

## Checks

- 320, 360, 768, 1024 and 1280 px, light and dark, axe: list (full, empty, filtered), record almost empty and full, 1 and 100 plans, each case of the price list (also only one waiting, already expired when saved, and every plan "Indisponível"), new list with 30 plans, images, removed ones, deal linked with and without a plan.
- Name, developer and plan of 200, 120 and 120 characters, and R$ 999.999.999,99, without a horizontal scroll.
- 65 m² at R$ 596.000,00, 116 m² at R$ 1.050.000,00 and 48 m² unavailable at R$ 540.000,00: "a partir de R$ 596.000,00" and "48 a 116 m²".
- A list until 31/01/2027 on 31 January and on 1 February; the next one entering on 1 February.
- Deal from an expired list: empty value and the sentence. New list: the deal does not change and shows the price of today.
- Two tabs save a price list: 409, nothing typed is lost.
- Titular, admin, broker, assistant and finance; agency; each flag off: no tab, no block, no request. A linked deal saved with the flag off still has its development after it is on.
- No CPF, CNPJ or name of a customer in an address, tab title or toast.
