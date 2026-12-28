# Importar extrato (`/financeiro/importar`)

Uses `phase-3-shared.md`.

## Purpose

Bring a bank statement (OFX or CSV) into a book, choosing what goes in. **Nothing is recorded before the last button**, and the page says so from the first step.

`h1` "Importar extrato". "Passo 2 de 4: Colunas" above each step's `h2`. An OFX file skips the columns, so it has "de 3". After the upload the address carries the import (`?importacao=`), so a reload within 24 hours opens the preview again. "Voltar" keeps what was chosen. The steps are not links.

## 1. File

- Book picker (it can only change in this step) and "Conta bancária" (required). Text: "Para fatura de cartão, lance as compras em Lançamentos."
- `FileField`: button "Escolher arquivo". Help: "OFX ou CSV, até 5 MB e 5.000 linhas. Baixe no site ou no aplicativo do seu banco." Shows name and size, "Trocar arquivo", and "Enviando… {N}%".
- Button "Continuar" / "Lendo o arquivo…".

| Error | Text, on the field |
|---|---|
| Wrong type | "Este arquivo não é um extrato OFX ou CSV. PDF e print não servem: no site ou no aplicativo do banco, procure exportar o extrato em OFX." † |
| Too large | "O arquivo passa de 5 MB. Baixe um período menor." |
| Too many lines | "O arquivo tem mais de 5.000 linhas. Baixe um período menor." |
| Empty | "Este arquivo não tem lançamentos. Baixe o extrato de novo, com um período em que houve movimento." † |
| Unreadable | "Não conseguimos ler este arquivo. Baixe de novo no banco ou tente o outro formato." |

**No bank account:** "Cadastre uma conta bancária para importar." and a link to Ajustes; the form is not rendered.

## 2. Columns (CSV only)

- "Mostramos as primeiras 5 linhas do arquivo." Small table in its own scroll container.
- Selects with the file's columns, prefilled when recognized: "Data", "Descrição", and the radio group "Valor": "Em uma coluna, com sinal" (select "Valor") or "Em duas colunas" (selects "Entradas" and "Saídas"). Checkbox "A primeira linha é o cabeçalho".
- No choice of date or number format: the system reads `31/12/2026` and `2026-12-31`, `1.234,56` and `1234.56`. Something it can read in two ways becomes a line with an error in the preview, never a guess.
- **Live example** with the first line: "22/12/2026 · Pix recebido · +R$ 1.500,00". If it cannot be read: "Não reconhecemos a data nesta coluna. Escolha outra."
- The same column twice: "Esta coluna já foi usada em {campo}."

## 3. Preview

- **Warning** (`Alert`) above everything, "Deixe de fora o que contaria duas vezes" †. In sight, what is about this file: "As Novas começam marcadas. Entre elas pode haver um valor que você já lançou, o pagamento da fatura do cartão, um movimento entre as suas contas ou um resgate com o rendimento junto." †, in a PJ book, the only one with commissions, "Comissão que caiu com outro valor também vem como Nova: na própria linha, toque em “É uma comissão, com outro valor”." †, because that line comes ticked and nothing on it says so, the rents of others, the lines to answer and the ones that look repeated. The rules that are always the same are folded behind "O que deixar de fora" †, a list of five questions, and one more item with `rental_months_enabled`:
  - "Já está em Lançamentos como Aguardando, com o mesmo valor? Deixe de fora e, lá, toque em Marcar como efetivado. Se a linha está marcada com Confira, responda nela." †
  - "Já está como Aguardando e caiu com outro valor (imposto, divisão)? Deixe de fora. Em Lançamentos, abra o lançamento, corrija o valor e a data e mude para Efetivado." † "Marcar como efetivado" asks only for the date, so it would keep the expected amount. In a PJ book the question is "Já está como Aguardando, com outro valor, e não é comissão?" †
  - "Duas parcelas caíram juntas? Deixe a linha de fora e, em Lançamentos, marque cada uma. Se a soma não bate, corrija os valores antes." †
  - "É o pagamento da fatura? Se as compras do cartão já estão no livro, deixe de fora e registre em Cartões. Se não estão, importe a linha como Gasto." †
  - "É um movimento entre contas do mesmo livro? Deixe de fora." †
  - Only with `rental_months_enabled`: "Desses aluguéis, entram no livro só a sua taxa e a comissão da locação. Se a taxa foi descontada do aluguel, ela não tem linha própria no extrato: lance à mão." † With `rental_fees_enabled` the second sentence is "Confirme a taxa em Taxas de aluguel." †
  Its height with everything it can say in sight, measured in December 2026: with the list folded, 706 px at 360 px, and 1,586 px at 320 px with large text; with it open, 1,370 px and 4,470 px. A new sentence here has to take the place of another.

  After the list, for another reason: "Deixe de fora também os resgates que vieram com o rendimento na mesma linha. Lance à mão: o valor investido como Resgate e o que rendeu como Receita. Se enviar este arquivo de novo, deixe a linha de fora outra vez." †

  In sight, only with `rental_months_enabled`: "Desmarque os aluguéis de imóveis de outras pessoas e os repasses aos proprietários: esse dinheiro não é seu." † It is the same for everybody and looks at no rental: these lines come as Nova, already ticked.

  First of all, only when the preview was opened by its address, and not by a file sent now: "Se você já tinha começado a conferir, as escolhas não ficaram guardadas. Confira de novo antes de importar." † The system does not know if there were any.

  **A file that went in before, in part.** A Nova with a date from the first to the last Já importada, both included, starts unticked, because nothing remembers what the person left out: "Parte deste arquivo já está no livro. As {N} Novas de {data} a {data} começam desmarcadas: marque só o que falta." †, or "A Nova {…} começa desmarcada: marque só se ela falta no livro." †, and "do dia {data}" † when it is a single day. It speaks of the lines and not of the file, because only they are recognized: the statement of the whole month, after the one of its first half, was never imported before. The text about the Novas then starts with "As outras Novas começam marcadas." †, or "Entre as Novas pode haver…" † when all of them are out. "Selecionar as {N} linhas deste filtro" ticks them as any other. After a 409, what the person had sent ticked stays ticked. A file has one bank account, so the days are always of that account. **Limits:** a CSV never has Já importada, so there nothing changes; a line that the bank added later to one of those days starts unticked too.

  In sight, with lines that look repeated, after how many they are: "A marca pode errar. Se o lançamento do livro ainda está Aguardando, veja abaixo." † What to do is the first of the folded rules. The line stays out, and nothing else settles that entry. The line itself says it when the entry waits (below).

  The system recognizes only some of these lines, so the person unticks the others. An entry in Aguardando already counts in the totals. The line of the bank becomes "Parece repetida" only with the same amount and up to 3 days apart, 10 for the payment of a charge or of a loan and for the fee of a rental, and 60 for a commission, also the one of a rental. The payment of an invoice is recognized only when it is already recorded in Cartões. A commission that arrives with another amount still comes as Nova, already ticked. A redemption left out comes back as Nova, because no entry has its amount.

- **Counts**, which are also the filter (radio group "Mostrar", `?situacao=`): "Todas 120", "Novas 98", "Já importadas 15", "Parecem repetidas 5", "Com erro 2". Only "Todas" and the situations that the file has: none with zero. Between "Todas" and "Novas": "Confira 5" †, the lines that may be an entry still Aguardando that they can settle, a commission or any other (`similar.can_settle`). They are not in "Parecem repetidas", nor in the "parecem repetidas" of the footer.

| Situation | Icon | Starts ticked | Text on the row |
|---|---|---|---|
| Nova | `Plus` | yes, except among the days that went in before | |
| Já importada | `CircleCheck` | cannot be ticked | "Importada antes nesta conta bancária." |
| Parece repetida | `Copy` | no | "Parecida com {descrição}, {data}, {valor}." When that entry is still Aguardando and the line cannot settle it (`similar.status` `pending`, `similar.can_settle` false: it is of a transfer, a charge or a loan, with a record of its own): "Parecida com {descrição}, {data}, {valor}, que ainda está em Aguardando. Se for o mesmo dinheiro, não importe esta linha: em Lançamentos, toque em Marcar como efetivado. Em transferência, abra o lançamento e mude a situação por lá." Of a charge †: "Parece a cobrança {nome}, de {data}, que ainda está em Aguardando. Se for, não importe esta linha: em Cobranças, toque em Registrar pagamento." † It speaks of a transfer in every one, because `similar` does not tell which entries are of a transfer. When the line can settle it (`similar.can_settle`) the label is "Confira" †, with `TriangleAlert`, because that money did not move in the book yet; the line has its own count and filter, "Confira" †: "Pode ser um lançamento que ainda está em Aguardando: {descrição}, previsto para {data}." †, or, for a commission (`similar.kind` `awaited_commission`), "Pode ser a comissão que você espera: {descrição}, prevista para {data}." †, and the three answers below. For an invoice (`invoice`, whose id is the one of the payment, so it opens no entry): "Parece o pagamento da fatura de {cartão}, já registrado em {data}. Se for, não importe esta linha." † For a movement between two accounts of the book (`account_move`, which opens no entry either): "Parece a movimentação com a conta {conta}, já registrada em {data}. Se for, não importe esta linha." † For a charge or a loan (`charge`, `loan`): "Parece {descrição}, já registrada em {data}. Se for, não importe esta linha." † |
| Com erro | `CircleAlert` | cannot be ticked | the reason: "Data inválida: 31/02/2026", "Valor com duas leituras: 1.234" |

- **Row:** checkbox, date, description, signed amount, situation and a "Categoria" select. Money in offers Receita, Resgate and Aporte categories; money out offers Gasto, Investimento and Retirada. Nothing is guessed: it starts empty.
- **A line that may be an entry still Aguardando,** of money in or out, has no checkbox. It may also be the entry that this same line created or settled before, and that went back to Aguardando, however far its date is now. It asks, with "Deixar de fora" † already marked, because the system only knows that the amount is the same:
  - "Deixar de fora": nothing happens.
  - "É esta comissão" †: "{descrição}, prevista para {data}, passa a Efetivado em {data do extrato}, em {conta}. Nenhuma receita nova é criada." † It asks for no category, because the one of the installment stays. The line is sent with `settles_entry_id`, the installment that the person saw.
  - For any other entry, "É este lançamento" †, in the same way: "{descrição}, previsto para {data}, passa a Efetivado em {data do extrato}, em {conta}. A categoria continua a mesma, e nenhum lançamento novo é criado." †
  - "É outro dinheiro" †: it goes in as any other line, and asks for the category.

  Answered line by line: "Selecionar as {N} linhas" and "Definir categoria" never touch it. Above the list: "Uma linha pode já estar no livro como Aguardando e começa de fora." † with "Mostrar só Confira" † right after, which is what to do: the line itself asks. It opens that filter with the focus on the list. An answer is forgotten when the entry beside the line is another one, or was settled meanwhile: it never becomes new money by itself.
- **A commission that came with another amount:** every line of money in that can be chosen, Nova or Parece repetida, of a PJ book, has the button "É uma comissão, com outro valor" †. The system never suggests it. It opens the sheet "Escolher a comissão" †:
  - "{descrição}, {data}. Entrou {valor}.", "Buscar pela descrição" † and the installments Aguardando of this bank account or of none, 20 a page, the newest date first: "Prevista para {data}, {valor}" † under each one. They are read each time the sheet opens.
  - One that is already of another line, by its amount or chosen here, is not among the options: "Já em outra linha deste extrato: {descrições}." †
  - With one chosen, above the buttons and as the description of the last one: "{descrição}, prevista para {data}. Esperado R$ 2.666,68. Entrou R$ 2.500,00. Diferença de R$ 166,68 a menos." †, "a mais" †, or "Sem diferença." † when the amount is the same and only the date is too far for the system to suggest it.
  - "Usar esta comissão" † (nothing chosen: "Escolha uma comissão." †). Nothing found: "Nenhuma comissão aguardando para esta conta bancária." † or "Nenhuma comissão aguardando com esta busca." †

  The line then says "{descrição}, prevista para {data}, passa a Efetivado em {data do extrato}, em {conta}. Esperado… Entrou… Diferença… Nenhuma receita nova é criada." †, asks for no category, and has "Trocar a comissão" † and "Desfazer a escolha" †, which gives it back as it came. "Selecionar as {N} linhas" and "Definir categoria" never touch it. It counts as a commission in the footer, by the amount that came in. It is sent with `settles_with_other_amount`, the installment and the amount that the person saw.
- **The same entry in two lines:** "O mesmo lançamento está em mais de uma linha. Deixe em uma só." †, or "A mesma comissão…" † when only commissions are being settled, and "Mostrar essas linhas", on the last button, before anything is sent.
- **In bulk:** "Selecionar as {N} linhas deste filtro" and, for the ticked ones, "Definir categoria": sheet, "Vale para as {N} linhas selecionadas, em todas as páginas. Se uma delas é diferente, escolha a categoria na própria linha." † (the second sentence only with two or more), with a category for "Entradas ({N})" and another for "Saídas ({N})". "Só nas linhas sem categoria" starts ticked.
- **Fixed footer:** "98 selecionadas · entradas R$ 12.000,00 · saídas R$ 8.400,00" and the button "Importar 98 lançamentos". When a ticked row has no category, the button takes the person there instead of failing: "Falta a categoria de 12 linhas." + "Mostrar essas linhas" (`?situacao=sem-categoria`).
- **"Pular para Importar (98 linhas marcadas)"** †, before the rows, shows only with the focus and takes it to the button of the footer: a page has 50 rows, with two or three stops each. It counts every ticked row of the file, commissions too.
- **Commissions are counted apart in the footer:** "1 comissão a efetivar: R$ 8.000,00" †, out of the selected and of "entradas", because it is no new money. The button says "Importar 98 lançamentos e efetivar 1 comissão" †, or only "Efetivar 1 comissão" †.
- **Other entries settled** are counted as "2 lançamentos a efetivar: entradas R$ 30,00, saídas R$ 40,00" †, money in and money out never added together, and the button says "Importar 98 lançamentos e efetivar 2 lançamentos" †. With commissions among them, all are "lançamentos".
- The entries go in as Efetivado: said above the list.
- 50 rows per page; ticks and categories survive changing page or filter. They live only in the open page: a reload brings the lines back but not the choices, so leaving asks "Sair sem importar?", "O arquivo fica disponível por 24 horas, mas as linhas e categorias escolhidas se perdem.", "Continuar aqui" / "Sair".
- 360 px: each row is a block, the checkbox beside date, description and amount; the select under it, full width. ≥ md: table.

## 4. Result

- `h2` "Importação concluída", focused. "98 lançamentos importados em {conta bancária}." and, when it applies, "20 linhas ficaram de fora: 15 já importadas, 3 não selecionadas, 2 com erro."
- **With commissions:** "98 lançamentos importados e 1 comissão efetivada em {conta bancária}." †, or only "1 comissão efetivada em {conta bancária}." † Then "Data prevista antes:" † with each one, or, with more than 5, the closed line "Datas previstas antes (40)" †, "Esta lista só aparece aqui." †, and, always on sight, "Se efetivou por engano, abra a comissão em Lançamentos, volte para Aguardando e use a data prevista." †, because the date in the book is now the one of the statement. The dates are not there after a try without an answer: the answer may be of that first request, with other choices.
- **With other entries settled:** "1 lançamento efetivado" † or "2 lançamentos efetivados" †, in the same places, and "abra cada um em Lançamentos" †.
- **Commissions with another amount:** before the dates, "Entrou com outro valor:" † with "{descrição}: Esperado… Entrou… Diferença…" for each one, and "Anote o valor esperado: se voltar para Aguardando, ele não volta sozinho e você precisa digitar. Se corrigir o valor, a linha do extrato não volta: se ela era outro dinheiro, lance à mão." † They come from `other_amounts`. **Limit:** the API works them out from the request that it answers, so whoever changes the choices after a lost answer may not see here a commission of the first request. The audit has it.
- **A line that may be an awaited commission stayed out,** and that commission was not settled by another line: "Uma linha parecida com a sua comissão ficou de fora. Se o dinheiro caiu, em Lançamentos, toque em Marcar como efetivado na comissão." † or "2 linhas parecidas com as suas comissões ficaram de fora. Se o dinheiro caiu, em Lançamentos, toque em Marcar como efetivado em cada uma." †, never saying that it is the same money. Link "Ver lançamentos aguardando" † to the income in Aguardando of the month they were planned for, or of the whole year when there is more than one month. When any of them is not a commission: "Uma linha parecida com um lançamento em Aguardando ficou de fora. Se é o mesmo dinheiro, em Lançamentos, toque em Marcar como efetivado nele." † or "2 linhas parecidas com lançamentos em Aguardando ficaram de fora. Se é o mesmo dinheiro, em Lançamentos, toque em Marcar como efetivado em cada um." †, and the link opens every type. Planned for more than one year, one link for each: "Ver lançamentos aguardando de 2026" †. It has its own name because the button below opens another month.
- Buttons "Ver lançamentos" (the month of the newest entry) and "Importar outro arquivo". In a PJ book with a contribution or withdrawal: link "Conciliar com o livro pessoal", with the year of the newest entry.

## Undoing an import, with `undo_import_enabled`

Rules: `../undo-import.md`. Every text here is †. Only in step 1, under the form, also without a bank account.

- `h2` "Importações feitas". Text: "As importações antigas, de antes desta lista, não aparecem aqui e não podem ser desfeitas de uma vez. Para corrigir uma delas, mude cada lançamento para Cancelado em Lançamentos."
- One row for each import: "{conta bancária}", "{data e hora} · 98 lançamentos importados e 1 lançamento efetivado", and the button "Desfazer importação", named with the account and the time for screen readers. An undone one has "Desfeita em {data e hora}" and no button. Without any: "Nenhuma importação para desfazer." 20 a page.
- The button opens the sheet "Desfazer importação", with "{conta}, {data e hora}". It reads everything again each time it opens:
  - "Vão para Cancelado (98)": description, day and amount with its sign. "Voltam para Aguardando (1)": the same, with "Volta para {data}, R$ …, {conta | sem conta}". More than 10 in a list: the first 10 and "Mostrar mais {N}", 50 at a time.
  - "Os cancelados saem dos totais, das metas e dos saldos. Depois, você pode importar o mesmo arquivo de novo."
  - Only with `rental_fees_enabled`: "Uma taxa de aluguel que você marcou como “Já está no Financeiro” por causa destes lançamentos continua confirmada: em Taxas de aluguel, toque em Restaurar nela."
  - Buttons "Desfazer importação" / "Desfazendo…" and "Voltar". Toast "Importação desfeita."
- **Blocked:** "Esta importação não pode ser desfeita, e nada mudou. Os lançamentos abaixo mudaram depois dela.", then "Mudaram depois da importação (2)", with each one and why: "Foi alterado.", "Foi excluído.", "Está em uma transferência.", "A comissão dele mudou: o negócio foi reaberto ou a parte do parceiro mudou." Then "Para corrigir os outros, abra cada um em Lançamentos.", and no button to undo.
- **Changed while the sheet was open:** nothing is undone, and the sheet reads again and shows the ones that stop it. In the very moment of the undoing it is the usual 409, with "Recarregar", which closes the sheet.
- **Undone meanwhile, by another person:** "Esta importação já foi desfeita."
- **Network or 5xx:** "Não deu para confirmar se “Desfazer importação” foi feito", as in the other sheets. Repeating is safe.

## States

- **Loading a large file:** "Lendo o arquivo…" with `aria-busy`; the page can be left without recording anything.
- **Every row already imported:** "Tudo deste arquivo já está no livro." and no import button.
- **Preview expired, or created by someone else:** "Esta prévia não está mais disponível. Envie o arquivo de novo." → step 1.
- **Something changed since the preview** (criterion 76): nothing is recorded; "{N} linhas mudaram de situação. Confira e importe de novo.", with the filter on those lines and the counts updated. A line whose entry is now another one, or was settled in another tab, counts as changed.
- **A chosen commission changed** (409 `commission_changed`): nothing is recorded, and the message of the API is shown: "Nada foi importado: uma comissão que você escolheu mudou no livro. Escolha a comissão de novo e importe." It does not say which, so every line of a commission with another amount goes back to unticked, even with a category chosen before, and the filter "Mudaram" shows them, without "Selecionar as {N} linhas deste filtro": one touch would tick them as new money. The other choices stay and the list is read again. A 422 on `lines[i].settles_with_other_amount` does the same, only for that line.
- **Network or 5xx on the last button:** "Não deu para confirmar se o extrato foi importado. Toque de novo em Importar, sem enviar o arquivo outra vez: nada entra duas vezes." †, with "Efetivar" when that is the button (without any answer, "Verifique sua conexão e toque…"). It does not say to try again, because sending the file again is another import; trying again never records twice. All rows go in or none.
- **Error:** shared error state.

## Screen readers

Each checkbox is named "{descrição}, {data}, {valor}, {situação}". The footer count is a polite live region, updated 500 ms after the last change. Bulk changes announce "Categoria definida em 40 linhas."
