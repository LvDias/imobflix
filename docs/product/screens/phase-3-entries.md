# Lançamentos (`/financeiro/lancamentos`)

Uses `phase-3-shared.md`.

## Purpose

Record money in seconds on the phone, and find any entry later.

## Page

- `FinanceHeader` with month; `h1` "Lançamentos".
- **"Novo lançamento"**: at 360 px, a fixed button with icon `Plus` and text at the bottom right, above the bottom bar (48 px high, 16 px from the edges); from md, in the header. The page keeps enough bottom padding and `scroll-padding` so that it never covers a row or the focus. Resumo has it too.
- **"Importar extrato"** (`variant="outline"`, link to `/financeiro/importar` that keeps the book), before "Mais ações" and also in Resumo. From md, "Importar extrato (OFX ou CSV)" on one line; below md, "OFX ou CSV" is a second line inside the button, which shares the line with "Mais ações", half each at 360 px. Accessible name: "Importar extrato, OFX ou CSV". It does not depend on the data: it is there while loading and on error.
- **"Mais ações"** (`variant="outline"`) opens a small sheet with rows: "Transferência entre livros", "Gasto pago com dinheiro pessoal" (PJ books only), "Importar extrato", with "Arquivo OFX ou CSV do banco" below it.

### Filters

| Filter | URL | Control |
|---|---|---|
| "Buscar" | `busca` | search in description and note; applied on Enter or 400 ms after typing |
| "Grupo" | `grupo` | select: the six groups and "Receitas e gastos" (`receita,gasto`) |
| "Categoria" | `categoria` | select with `<optgroup>` per group |
| "Subcategoria" | `subcategoria` | select; appears once a category is chosen |
| "Forma" | `forma` | select |
| "Situação" | `situacao` | select: the three states and "Efetivado e Aguardando" (`contados`) |
| "Conta ou cartão" | `origem` | select, `<optgroup>` "Contas bancárias" / "Cartões" |

- **Entries of one commission** (`comissao`, only by link): every date, without the period. "Só os lançamentos de uma comissão, de todas as datas." and "Ver todos os lançamentos".
- **One entry** (`lancamento`, its id, only by the link of a payment of a charge or of an installment of a loan): only that entry, without the period. By the id and not by the name, because the entry keeps the name that the charge or the loan had on the day of the payment. "Só o lançamento que você abriu." † and "Ver todos os lançamentos", which goes back to the month of the payment, as any change of filter does. Gone: "Não encontramos este lançamento" †, "Ele pode ter sido excluído." †
- **360 px:** search in sight; the others behind "Filtros" (with the count, "Filtros (2)"), in a sheet with "Aplicar" and "Limpar filtros".
- **≥ md:** search, group, category and status in a row above the table; the rest behind "Mais filtros". Each applies on change.
- Any filter change goes back to page 1 and announces "{N} lançamentos."

### Totals of the filter

Between filters and list, a `<dl>` with the counted total of each group **for the whole filter, not for the page** (criterion 21): "Receitas", "Gastos", "Investimentos", "Resgates", "Aportes", "Retiradas". Groups with zero are left out. 360 px: up to two per row. With a cancelled one on the page: "Cancelados aparecem na lista, mas não somam."

### List

Newest date first.

- **360 px**, two lines per row: description and signed amount; then "12/12 · Marketing · Cartão Azul" and the status badge or, when it can be settled here, "Aguardando" first in that text and "Marcar como efetivado" in place of the badge, so that it takes no line of its own. Long descriptions wrap to two lines, then ellipsis; the amount never wraps.
- **≥ md:** columns "Data", "Descrição", "Categoria" (group icon, category, subcategory in muted), "Conta ou cartão", "Situação", "Valor", actions.
- **Efetivado has no badge**, on any width: it is the usual one, and only screen readers hear it. Aguardando and Cancelado do.
- Marks after the description, as muted text: "Transferência", "Gasto pessoal", "Fatura paga", "Comissão", "Cobrança", "Importado".
- Row action on Aguardando entries of a bank account or without one: "Marcar como efetivado". Small sheet with "Data" (the entry's date, or today when that one is in the future) and "Se o dinheiro caiu em outro dia, corrija a data. O mês do lançamento muda junto." Button "Marcar como efetivado", toast "Lançamento efetivado." Card entries do not have it: they become Efetivado when the invoice is paid.

## "Baixar em planilha" †

A button (`Download`, `variant="outline"`) between the totals and the list, on any width. The file is the CSV of the dashboards (`dashboards.md`): `;` between cells, comma in the decimals, the mark that keeps the accents, and an empty cell for what has no value.

1. **What goes:** every entry of the filters in use, of every page, in the order of the list, the newest date first. One line each.
2. **Columns:** "Data" (`22/12/2026`), "Descrição", "Grupo", "Categoria", "Subcategoria", "Forma", "Conta ou cartão", "Situação", "Valor", "Valor cancelado", "Observação".
3. **Money is a number,** without "R$", with the sign of the list: Gasto, Investimento and Retirada are negative. A cancelled entry has its amount in "Valor cancelado" and nothing in "Valor", so the sum of "Valor" is the balance of the filter and never counts what does not count on the screen.
4. **A text never runs as a formula:** one that starts with `=`, `+`, `-` or `@`, also after spaces, goes with an apostrophe in front.
5. **After an empty line,** out of the table: "Período: dezembro de 2026." or "Só os lançamentos de uma comissão, de todas as datas.", "Livro: {nome}" and, with any other filter, "Só os lançamentos dos filtros escolhidos."
6. **Name:** `imobflix-lancamentos-de-dezembro-de-2026.csv`, `imobflix-lancamentos-de-2026.csv` or `imobflix-lancamentos-de-uma-comissao.csv`. Never the book, the search nor a customer, because the name stays in the history of the browser.
7. **Nothing to download:** without entries there is no button. Nor in the one entry of a link (`lancamento`).
8. **Very many:** up to 5.000 entries. Above it no file is made: "São mais de 5.000 lançamentos, o limite da planilha. Escolha um mês ou use um filtro."
9. **Never cut nor mixed:** the pages are read of 100 and, when there are several, read again to compare. If anything changed meanwhile, no file is made: "Os lançamentos mudaram enquanto a planilha era preparada. Baixe de novo.", and the list reloads. A failure in any page makes no file either.
10. **While it reads,** the button says "Preparando…", also to screen readers (`role="status"`), keeps the focus and takes no other press. Changing the filter, the period or the book, or leaving the page, gives the download up. At the end: "Arquivo baixado."
11. **Who may:** whoever opens the book, as for the list. A transfer with a book that the person cannot open goes as in the list, "Transferência com outro livro", without its note. An access lost while reading makes no file.
12. **Not in the audit,** as the file of the dashboards: it is made in the browser, from readings that the person already has, and kept nowhere. Only the export of a customer, which the server makes with documents without a mask, is recorded.

## New or edit entry (sheet)

Title "Novo lançamento" / "Editar lançamento". Quick entry on the phone needs only amount, description and category (criterion 22): they fit above the keyboard line without scrolling, and the rest comes filled.

| Field | Label | Behavior |
|---|---|---|
| type | radio group "Tipo": Gasto, Receita, Investimento, Resgate, Aporte, Retirada | starts on Gasto. Compact options that wrap, 44 px. Only narrows the category list: the category carries the group |
| `amount` | "Valor" | `MoneyField`, `text-lg` |
| `description` | "Descrição" | |
| `category` | "Categoria" | select; no preselection: "Escolha uma categoria." |

No steps here: a simple expense keeps its few taps. Under them, two closed groups, each one a button (`aria-expanded`) that says what is already filled and opens in place. An error in a hidden field opens its group, with the focus on it.

- "Hoje · Banco Exemplo · Efetivado" with "Mudar": account, date and status. From md and when editing, these fields are always in sight, without the button.
- "Mais detalhes" † with, for example, "Marketing digital · Boleto · 3 parcelas · Mensal · com observação": the rest. Only what is not the default shows, besides the method. It starts closed also from md and when editing.

| Field | Label | Behavior |
|---|---|---|
| **"Hoje · …"** | | |
| `source` | "Conta ou cartão" | select with "Contas bancárias", "Cartões" and "Sem conta". Cards only for Gasto. Starts on the last account used in this book in this browser, if it still exists; otherwise "Sem conta" |
| `date` | "Data" | today. For a card: "O gasto conta no mês da compra, mesmo que a fatura vença depois." |
| `status` | radio group "Situação", with "Efetivado: o dinheiro já entrou ou saiu. Aguardando: ainda não." † under it, unless the card or an undone commission has its own help | below |
| **"Mais detalhes"** | | |
| `subcategory` | "Subcategoria (opcional)" | those of the category plus those valid for all |
| `method` | "Forma" | select: Pix, Boleto, Transferência, Cartão de débito, Dinheiro, Outro; starts on Pix. Choosing a card makes it "Cartão de crédito", as text, because the two always go together (criterion 18) |
| `installments` | checkbox "Parcelar" + "Número de parcelas" | 2 to 120; only when creating |
| `frequency` | "Periodicidade (opcional)" | select: Única, Mensal, Anual. Help: "Só para consulta. Não cria outros lançamentos. Para ser avisado todo mês, use Cobranças.", where "Cobranças" is the link; with something typed, it asks before discarding |
| `note` | "Observação (opcional)" | textarea |

- **Changing the type** clears the category and subcategory. If a card was chosen and the type is no longer Gasto, it goes back to "Sem conta". Both changes are announced.
- **Status:** starts Efetivado for a date up to today and Aguardando for a future one, following the date until the person touches it. With a card, the options are only Aguardando and Cancelado, with "Fica aguardando até você registrar o pagamento da fatura."
- **A settled commission that goes back to Aguardando** loses its date and its account, because settling put there the day and the account of the money, and with the account of a wrong statement the right one would not find it: "Informe em Data quando você espera receber. Em Conta ou cartão, deixe Sem conta até o dinheiro cair. Se entrou com outro valor, volte o Valor para o que você espera receber." † The amount stays the one of the money: the expected one does not come back by itself. The field has the help "O dia em que você espera receber." † and has to be filled in. Going back to Efetivado, or to Cancelado, returns the date and the account it had. What the person already changed stays. The result of the import shows the planned date that was replaced, and the audit of the entry keeps it.
- **Installments:** a live summary: "3 parcelas: a 1ª de R$ 33,34 e as outras de R$ 33,33. De 22/12/2026 a 22/02/2027." With no remainder: "4 parcelas de R$ 25,00." Dates come from the original day: from 31/10, "30/11" and "31/12". Too small an amount: "O valor é baixo demais para {N} parcelas." The label of the amount becomes "Valor total". The first installment follows the status chosen; the others start Aguardando.
- **Resgate:** under the type, "Informe só o valor que você tinha investido. O que rendeu entra em outro lançamento, como Receita."
- **Aporte or Retirada, when the person sees another book:** "É dinheiro entre um livro seu e outro? Registre como transferência, para aparecer nos dois." with a link that opens the transfer sheet and keeps date, amount and description.
- Buttons: "Salvar" and, when creating, "Salvar e lançar outro", which keeps type, date and source, clears the rest, focuses "Valor" and announces "Lançamento salvo."
- Toast: "Lançamento salvo." Outside the open month: "Lançamento salvo em janeiro de 2027." with the action "Ver".

### Editing

- An installment, whose description ends in "(2/12)", shows "A alteração vale só para esta parcela." The number stays in the description, so it needs no separate mark in the list.
- An entry created by a transfer, a personal-money expense, a charge payment or a loan installment shows where it came from: "Criado por {origem}. Para mudar valor, data ou situação, abra {origem}." with the link. Amount, date, status, account and description are text, not fields. Category (of the same group), subcategory and note can still change. It has no "Excluir": undoing happens at the origin (criterion 24). The share of a partner: "É a parte do parceiro numa comissão. Para mudar valor, data ou situação, abra a comissão. Se ela não estiver em Confirmadas, procure em Pendências." † with the link to Confirmadas, because the entry does not know the situation of the commission. Cancelled, which only the reopening does: "Este repasse foi cancelado porque o negócio foi reaberto. Para tirar o parceiro, abra a comissão." † with the link to Encerradas.
- **Card entry:** in the form, one closed line: "Fatura de janeiro de 2027", "Fecha em 05/01/2027 · Vence em 12/01/2027 · Mover de fatura" † (without the last part when it cannot move). In the sheet opened from the invoice, where there is nothing else to do, it is open. Inside, "Mover para a fatura anterior" and "Mover para a próxima fatura" (criterion 36). Help: "Use se o banco colocou a compra em outra fatura. O mês do gasto não muda." Applies at once, toast "Movido para a fatura de fevereiro de 2027."
- An entry in a paid invoice: amount, date, card and status are blocked: "Esta fatura está paga. Desfaça o pagamento para alterar."
- **Another book:** nothing moves an entry. Above "Excluir", for who has more than one book: "Para mudar de livro, lance de novo no outro livro e depois mude a situação deste para Cancelado." † Never by removing it: the next statement with those days would offer its line as "Nova", and the money could end in both books. A cancelled one is out of the sums, can be undone, and its line stays "Já importada". Not of one already cancelled, nor of one made by a charge, a loan or a transfer, or in a paid invoice, whose sheet has no "Situação", nor of a commission, which would leave the confirmed ones and not come back to "A revisar".
- **"Excluir"** (destructive, after a border). `ConfirmDialog` "Excluir este lançamento?", "Ele sai de todos os totais, e não dá para desfazer. Se ele só não aconteceu, mude a situação para Cancelado e mantenha o histórico." † (of a commission, also "A comissão não volta para A revisar." †), "Excluir lançamento". For an installment, the dialog has a radio group (criterion 24): "Só esta" (start value) / "Esta e as próximas". Help on the second: "Exclui só as que estão aguardando. As efetivadas, as ligadas a uma transferência e as de fatura paga continuam." Toast: "Lançamento excluído." or "{N} parcelas excluídas."

## Transfer between books (sheet)

Title "Transferência entre livros". Text: "Registra a saída em um livro e a entrada no outro. O dinheiro não é movimentado."

Two steps (`FormSteps`, as in `properties.md`, section 2), sent once at the end: "De onde para onde" † with the books, "Valor", "Data" and "Situação"; "Descrição e categorias" † with the rest and the summary. Changing a saved one has no steps: "Valor", "Data", "Descrição" and "Situação" are in sight, and each side is one closed row, "Em {livro}" †, that says what is in it, such as "Outras receitas · Sem conta" † ("Sem categoria" † when it was emptied). Inside: the category, the subcategory, the account and, when the sides have different ones, the description, which the row then says first. An error opens the row, with the focus on the field. An expense with its contribution is the same, with "Em {livro} (gasto)" and "Em {livro} (aporte)", and "Observação" in sight. That the sides have another date or situation, and that one was paid with a card, stay outside the rows.

| Field | Behavior |
|---|---|
| "De" / "Para" | selects with the person's books; "De" starts on the open book. The same book twice: "Escolha dois livros diferentes." Button "Inverter" between them |
| "Valor", "Data", "Descrição" | description starts as "Retirada para {livro}" or "Aporte de {livro}" |
| "Categoria em {livro de saída}", "Categoria em {livro de entrada}" | prefilled: PJ → PF, "Retiradas dos sócios" and "Outras receitas"; PF → PJ, "Empresa" and "Aportes dos sócios". The side that sends offers Retirada and Gasto categories; the side that receives, Aporte and Receita. Under the first one, PJ → PF: "É pró-labore? Escolha Pessoas aqui e Trabalho no livro pessoal." A suggested category that no longer exists leaves the field empty. "Salvar" before the categories arrive waits for them with "Salvando…"; changing something meanwhile gives it up |
| "Conta bancária em {livro}", twice, optional | the accounts of each book |
| "Situação" | one for both sides |

- Summary above the button: "Sai R$ 5.000,00 de Imobiliária (Retirada) e entra em Pessoal (Receita)."
- Moving money between accounts of the same book is not recorded; the "Escolha dois livros diferentes." error adds "Mover dinheiro entre contas do mesmo livro não muda seus totais."
- With one book only, the row in "Mais ações" is still there and the sheet explains: "Para transferir, você precisa ter acesso a dois livros." Who can create books also gets "Criar livro" (`/financeiro/ajustes?secao=livros&novo=1`); the others, "Peça ao titular da conta."
- Edit and delete always act on both sides: "Excluir a transferência?", "Os dois lados serão excluídos."
- **Person who sees only one of the books:** description "Transferência com outro livro", no other name, no detail and no edit. Opening it: date, amount, category of the visible side and "Só quem tem acesso aos dois livros pode alterar."

## Expense paid with personal money (sheet, PJ only)

Title "Gasto pago com dinheiro pessoal". Text: "Cria um gasto da empresa e um aporte seu, do mesmo valor. O saldo da empresa não muda."

- Two steps, as in the transfer: "O gasto" † with the text above, "Valor", "Descrição", "Data", "Categoria do gasto" and its subcategory; "Livro pessoal e situação" † with the rest. "Categoria do aporte" is in the second, only when the suggested one is gone.
- Fields: "Valor", "Descrição", "Data", "Categoria do gasto", "Subcategoria (opcional)", "Situação" (starts Efetivado), "Observação (opcional)". No account or card of the company: none was used.
- **"Livro pessoal de onde saiu (opcional)"** (criterion 35): select with the PF books the person sees and "Não informar", the start value. Not rendered without a PF book. With one chosen: "O gasto também aparece em {livro}, na categoria Empresa."
- With "Não informar", above the button: "O aporte aparece em Conciliação, para você parear com o livro pessoal."
- Toast "Gasto e aporte registrados." Edit and delete act on everything created together, and the delete dialog lists it: "O gasto, o aporte e o lançamento em {livro} serão excluídos."

## States

- **Loading:** 8 skeleton rows.
- **Empty month:** icon `ReceiptText`, "Nenhum lançamento em dezembro de 2026", "Registre o que entrou e o que saiu ou importe o extrato do banco, em OFX ou CSV.", buttons "Novo lançamento" and "Importar extrato", both `outline`. With a filter, no import.
- **Nothing with these filters:** "Nenhum lançamento com esses filtros", button "Limpar filtros".
- **Nothing with a search:** it looks only at the period, so the page says which one: "Nada em dezembro de 2026" †, or "Nada em dezembro de 2026 com esses filtros" † when there are others, and "A busca olha só o período escolhido." † The button "Buscar em todo o ano de 2026" † keeps the search and the other filters, and puts the focus on the heading of the list. January offers the year before too, and a whole year with nothing offers the one before it. "Limpar filtros" stays.
- **A search that finds something in a month** says below the list, after the pages, "Esta busca olhou só dezembro de 2026." †, with the same buttons for the whole year. Not in a whole year, nor without a search.
- **No category in the book:** in the sheet, "Este livro ainda não tem categorias de {grupo}." with a link to Ajustes.
- **Error:** "Não foi possível carregar os lançamentos."

## Keyboard

Opening the sheet to create puts the focus on "Valor" (a sheet the person asked for, so moving there is expected); to edit, on the title. Enter in a text field saves, or goes to the next step where there is one. The type options move with the arrow keys.
