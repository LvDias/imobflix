# Panel (`/painel`)

The numbers of the work of a person on one page. Who never assembled one gets the **ready panel**, the same for everyone, and changes it in "Editar painel" †. A person may have up to ten of their own ("Several panels"). Texts marked † wait for the owner of the product.

## Menu

"Painel" † comes after "Início". On the phone it is in "Mais", and takes a direct place only when the role cannot open the four usual ones.

## Cards of the ready panel

| Card | Reads | Period | Drawn as | Width × height |
|---|---|---|---|---|
| "Receitas" † | income of the book | this month | number | 3 × 4 |
| "Gastos" † | expenses of the book | this month | number | 3 × 4 |
| "Resultado" † | income less expenses | this month | number | 3 × 4 |
| "Quanto sobra de cada receita" † | the formula `=SE([Receitas]=0; 0; [Resultado]/[Receitas])` | | percentage | 3 × 4 |
| "Fatura do cartão" †, with a credit card in the book | the invoice of one credit card | now | the invoice | 12 × 5 |
| "Receitas e gastos por mês" † | both | this year | columns | 6 × 8 |
| "Gastos por categoria" † | expenses | this month | ring | 6 × 8 |
| "Negócios abertos por etapa" † | how many | now | bars | 6 × 8 |
| "Negócios fechados por mês" † | how many | this year | columns | 6 × 8 |

- Who does not open Financeiro (`finance:access`) or Negócios (`customer:read`) gets the panel **without** those cards, and nothing is asked about them. With neither: "Nada para mostrar no painel." †
- Money of Financeiro is only what was settled, and the line of the period says so in each card: "Dezembro de 2026 · efetivado" †. "Resumo" has numbers with the same names that also add what is pending.
- **Book:** one at a time, chosen in "Livro" when there is more than one; `livro` in the address, as in Financeiro. A book that is not in the list opens the first one. Without any book: "Os números do Financeiro aparecem aqui quando você tiver um livro." † and "Abrir Financeiro".

- **Without any number** †, only in the ready panel: when everything was read and all of it is zero, also in the month before, and there is no credit card, one text takes the place of the cards. "Ainda não há números para mostrar." † "O painel se preenche sozinho com os seus lançamentos e negócios. Do Financeiro, só conta o que já foi efetivado." † It names only the areas that the person opens. "Novo negócio" is for who may write, and "Novo lançamento" opens the book; without a book it is "Abrir Financeiro". With more than one book: "Ainda não há números para mostrar neste livro." †, because another one may have them. A panel that the person arranged is shown as it is. **Limit:** in a new year, who used the last one and has nothing yet in this one, nor in December, reads the same text.

## Money of the deals, balance and properties

More cards in "Pôr cartão", all of them from numbers that the server already gave, so without a switch. None is in the ready panel.

- **"Negócios abertos"** †, a number; **"Valor em negociação"** †, a number, and **"Valor em negociação por etapa"** †; **"Valor fechado"** †, also by month; and **"Valor perdido por motivo"** †. The value is the one of the deal, and never the commission. A deal without a value is left out of the sum, and only deals without a value are "Ainda sem valor".
- **"Saldo do período"** †, also by month: the "Saldo do mês" of Resumo, with only what was settled. "Resultado" leaves out investments, redemptions, contributions and withdrawals.
- **"Imóveis por finalidade"** † and **"Imóveis por tipo"** †: only the available and the reserved, as the list opens, and the card says so: "Só os disponíveis e os reservados." †, "Os disponíveis e os reservados de toda a imobiliária." † or "Só os disponíveis e os reservados em que você é o captador." †

## Credit card

Two cards, each of **one** credit card. The panel says "cartão" of what is on it, so this area and these titles always say of what.

- **"Fatura do cartão"** †: the name of the credit card, the invoice and its state, what is to pay, "Fecha em … · Vence em …", "Disponível R$ 4.800,00 de R$ 8.000,00" or "Limite ultrapassado" and "Ver faturas", which opens that invoice in Cartões. The invoice, the numbers and the words are the ones of that screen (`phase-3-cards.md`, `components/shared/invoice.tsx`): the oldest with something to pay or, with none, the open one. So it is never a paid one.
- **"Limite disponível"** †: the name, what is available and "de R$ 8.000,00".
- Neither has a period, and nothing is paid here.
- **In the ready panel,** below the four numbers: only the invoice, of the credit card that is due first and, on the same day, of the first in the list. Without a credit card, nothing changes. When the list of them fails the panel opens without it.
- **In "Pôr cartão",** a row for each credit card of the book, "Fatura do cartão: Cartão Azul" †. With none: "Nenhum cartão neste livro." and "Cadastrar cartão". When the list fails, only this area says so, with "Tentar novamente".
- **In "Ajustar cartão",** "Qual cartão de crédito" †. Another book asks for another one: "Escolha um cartão de crédito." †
- **The name is never saved:** it comes with the reading and leaves with the access. The title of the card does not have it. In "Usar um cartão" and in the suggestions of a formula it is beside the title, "Fatura do cartão (2) · Cartão Verde" †: two of them have the same title.
- **Removed, or without access:** "Este cartão de crédito foi excluído ou você não tem mais acesso a ele." † with no name, number or link. The server does not tell the two apart.
- A purchase is pending until its invoice is paid, so "Gastos", which has only what was settled, does not count it yet.

## Only a part of the numbers

In "Ajustar cartão". The server already had these choices, so there is no switch.

- **"Categoria"** †, in "Receitas" and "Gastos", as a number or by month: all of them, or one of its book. Another book starts again from "Todas" †.
- **"Etapa"** †, in "Negócios abertos" and "Valor em negociação": all of them, or one that is open.
- **"Contar também o que está pendente"** †, in every card of the book: the line of the period then says "efetivado e pendente" †, and the empty card "Nada efetivado nem pendente em dezembro de 2026." † A purchase on a credit card is pending, so this is how it counts before its invoice is paid.
- **The card says what it counts** after its period, "Marketing", also while editing, and its file says "Só: Marketing" †. The name is never saved: it comes from the lists of now and is not there without access. When it is not in the list any more, or the list fails: "só uma categoria" † or "só uma etapa" †, and "Como está agora" in the choice.
- **A removed stage has no number:** "Esta etapa foi excluída ou você não tem mais acesso a ela." † The server does not tell the two apart. A removed category still has the number of its entries.
- **The title does not change by itself,** and the field says why it matters: "O cartão diz qual é. Mude também o título: é por ele que uma fórmula encontra o cartão." †

## Reading

- One request for all the cards, when the page opens and with "Atualizar" †. Nothing by itself: no interval, and nothing on the way back to the tab.
- **Nothing outlives the page or a refusal.** When the reading as a whole fails, the older numbers leave the screen: it may have failed because they are not of the person any more. The key of the reading holds the cards, so a permission that is lost takes its numbers with it.
- **When the role or a permission changes**, the numbers on the screen leave at once and are read again (`DashboardsWatch`), also when the person still opens the same areas.
- Without network, "Atualizar" fails like any other reading: the numbers leave and the page says so.
- A formula uses only the last answer (`lib/formula/panel.ts`). A card without access or that failed makes the formula say the same, and never a number.

## States of a card

| State | Text |
|---|---|
| Loading | a grey block, after 200 ms |
| No access, for any reason | "Você não tem mais acesso a estes dados." † |
| Failed | "Não foi possível ler estes dados." † |
| Without a value yet | "Ainda sem valor" †, never zero |
| Everything is zero | "Nenhum gasto efetivado em dezembro de 2026." †, "Nenhum negócio aberto agora." † and so on |
| Does not cover every book | the number and "Não cobre todos os livros." † |

The whole reading: "Não foi possível ler os números do painel." †; after too many: "Muitas atualizações seguidas. Espere um minuto e tente de novo." †

## Numbers and charts

- A number shows the month before in reais, "Em novembro: R$ 3.200,00" †, and not a percentage: in the first days of a month it would always look like a fall.
- **Bars and ring** have the name and the number of each part written beside them. The ring draws the five largest and "Demais" †, which is the rest of the total. When a part is below zero, bars take its place.
- **By month** a card may be columns, lines, area or a table; **by part**, bars, ring or a table; and a number may become the months of a year. Lines are straight between the months, and two areas are not summed. A month with a value between months without one, as January of a new year, is a point: a line would have nothing to join.
- **Columns, lines and area** have "Ver em tabela", as in Financeiro, and a sentence for screen readers with the highest month. The library of charts is downloaded only when the chart is seen; if its file does not come, the table still has the numbers.
- Income and expense keep the colours of Financeiro.

## Editing

"Editar painel" † puts a bar at the top, which goes along with the page: "Pôr cartão" †, "Cancelar" and "Pronto" †. Nothing is saved before "Pronto", and "Cancelar" or another page asks first: "Descartar as mudanças do painel?" †

- **On each card:** "Mover para antes" and "Mover para depois" †, which do for the keyboard and for who hears the page what dragging does; "Ajustar" † and "Tirar" †.
- **"Ajustar cartão":** the title, how to show it (a block for each way, with a small drawing of it made of invented numbers; Luan, 2026-12-26), the period, the book when there is more than one, the width on a computer (a quarter, a third, half, two thirds, three quarters or the whole line) and the height ("Baixo", "Normal", "Alto" †). Only what fits that card is there; a size that the hand left between two of them is "Como está agora" †.
- **One chosen month:** where "Mês passado" is offered, "Período" also has "Escolher o mês" †, and then "Qual mês" †, from the one of now to three years back. It begins in the same month of the year before, so that a formula may compare it with this one. The card stays in that month: "O cartão fica neste mês, também quando o mês virar." † By month there is no such choice.
- **"Pôr cartão":** what the person opens, by area, each with the small drawing of how it is born, the same of "Como mostrar". With large text on a phone the drawings are not there. The card goes to the end (with the mouse, where the person puts it: "By hand"), with the book that the panel already uses. At most 24 cards of numbers.
- **Numbers while editing:** the ones already read stay. A card that is new, or that asks for something else, says "O número aparece quando você tocar em Pronto." †: each reading counts for the limit of a minute, and an arrangement half done would spend them.
- **A formula is written, not calculated**, so that a heavy one can always be changed. A card that a formula uses leaves with the formula, after a question that names it: the server refuses a formula that cites a card that is not there.
- Without a change, "Pronto" sends nothing.

### By hand

- **Moving:** with the mouse, by any place of the card; with a finger, by the handle, because a finger on the card scrolls the page. **Size:** any side or corner on a computer; only the bottom on a phone, by the mark in its middle, because every card has the whole width and a finger beside the mark scrolls the page. A second finger changes nothing.
- The card follows the hand all the time. A shadow shows where it will land, the others slide to make room, and on letting go it slides to its place. Near the top or the bottom of the screen the page goes along.
- **Nothing is changed before the hand lets go**, and nothing is saved before "Pronto". Escape, a touch that the browser takes, another window, or a phone that turns give everything back.
- **A new card, with the mouse:** "Pôr" closes the sheet and the card is born under the mouse. A click puts it, and the page goes to it when it lands out of sight; to press and pull also gives its size. It may be dragged from its row in the list too. Escape gives it up; any button or Enter puts it where the shadow is, so that "Pronto" does not lose it. With the keyboard or a finger it goes to the end. A second press while the sheet closes brings nothing more.
- The bar says what the hand may do: "Arraste o cartão para mover. Puxe qualquer borda para mudar o tamanho." †; with a new card, "Clique onde quer pôr, ou aperte e puxe para já dar o tamanho. Esc desiste." † or "Solte onde quer pôr. Esc desiste." † It always has the height of two lines, so that the cards do not jump, and is not there on a phone.
- Who hears the page gets the place and the size at the end: "Receitas: posição 1 de 8, largura 5 de 12, altura 6 de 12." †
- Who asks for less motion sees no sliding. No formula is calculated and no chart is drawn again during the gesture, except by the size of the card itself.

### The formula

"Criar com fórmula" †, first in "Pôr cartão", and "Ajustar" on a card that already has one. At most 30.

- **"Fórmula":** starts with "=". The names of the cards, the columns after a point and the functions are offered while the person types; arrows and Enter choose, and the first Escape closes only the list. "Usar um cartão" †, "Exemplos prontos" † and "Funções" † put the same by touch, where the cursor is. An example is only there when the panel has its cards. It changes the title only when nobody wrote it: empty, "Minha conta" or the one of an example. Over a formula already written, it says "O exemplo entrou no lugar da sua fórmula." † with "Desfazer", until the person writes again.
- **"Como vai ficar"** †: the result, calculated after a pause of the typing and with the ceiling of the panel. With a card that was not read yet: "A conta usa um cartão que ainda não foi lido. O resultado aparece quando você tocar em Pronto." †
- What is wrong is said below the field, in the words of the engine. A formula that cannot be read does not enter the panel. One that only has no result now, as a division by zero, does, and the card says why.
- **A percentage beside money, a count or a number above 1 is refused** (`lib/formula/percent.ts`): `[Receitas]-10%` would take ten cents, as in a spreadsheet. The sentence brings the formula that takes a tenth. The same when it comes from a card shown as a percentage, from `SE`, or inside `SOMA`. And a percentage compared with a number above 1 without "%": `[Margem]>30` is never true, because 40% is 0,4. "Para comparar com 30%, escreva 30%." † The same with a card that is money or a number, as a goal written `=30`: "Para comparar uma porcentagem com [Meta], esse cartão precisa mostrar uma porcentagem, como 30%." † Money divided by money may be a margin or how many times, so `[Resultado]/[Receitas]>30` is calculated, with a notice: "Se 30 é uma porcentagem, escreva 30%." † It also shows when the 2 of "more than twice" is meant. Percentage with percentage is accepted, and so are 0 and 1. Money divided by a count is still money: `[Receitas]/[Negócios]-10%` is refused too. Limits: one card divided by another of the same unit is not known to be a percentage, so `[Receitas]-[Resultado]/[Receitas]` passes; nor is what comes from `10%*2` beside a number of 100 or more.
- `SOMASE` says when no row has the text, also with `<>`, where a wrong name adds everything. The three characters that nobody sees (U+200B, U+2060, U+FEFF) leave a text between quotes, and do not tell two texts apart.
- **A comma before exactly three digits** is read as a decimal, and the result says it: "Lemos 40,000 como 40. Para 40.000, escreva 40000." † Not for `0,125`, nor before `%`, nor with four digits or more before the comma: nobody writes thousands like that.
- Limits, as in a spreadsheet: `SOMA(10,20)` adds only 10,20, because the comma is of the decimals; and money added to a count gives a number, without a word. "Funções" says both.
- **"Mostrar como"** †: money, number or percentage. Until the person chooses, it follows the formula: money divided by money is a percentage, also between parentheses, and so is a count divided by a count. What cannot be told is a number, and never money.
- "Título", with "Não escreva nome de pessoa." †, the width and the height.
- **At sight:** the field, its suggestions, the result, the title and the button. Closed, one touch away: "Exemplos prontos", "Usar um cartão", "Funções" and "Formato e tamanho" †, whose line says what is chosen: "Dinheiro (R$) · Um quarto da linha".
- It is saved with the codes of the cards and shown with their names of now: a card that changes its title breaks nothing.

### Saving

- The first saving makes the panel of the person, and from then on the ready one is not shown: it is one of the arrangements of "Novo painel". The book is of each card, and "Livro" leaves the top of the page; with more than one book, each card says its own.
- **Changed in another place** (409): "Nada foi salvo: este painel mudou em outro lugar." † with "Recarregar". The version is the one of when the editing began, and not of a later reading.
- **Erased in another place** (404): "Pronto" makes the panel again, beside the ones that there are. With ten of them nothing is saved, the page says so and what was changed stays.
- **While it is sent**, the cards, "Pôr cartão" and "Cancelar" stand still: a change made then would be lost without a word.
- **Without an answer:** "Não deu para confirmar se o painel foi salvo." † On the second try the page reads the panel first: if it is already the one that was sent, it is done, and no second panel is made. If the person changed something meanwhile, what they had sent before is not a change of somebody else.
- **After a lost answer,** "Pronto" sends even when everything is back to how it began, and "Cancelar" reads the panel again and says "O último envio pode ter sido salvo." †
- **Limit:** "Excluir painel" carries no version, so it also erases a panel that was changed meanwhile in another place.
- Two devices that change the ready panel make one each, and both are in the list: nothing that was arranged is lost.
- A card of a newer version of the site only offers "Tirar": the server does not save a panel with it.
- The code of a new card is short (`c9`), because a formula cites cards by their codes and has a ceiling.

## Several panels

Up to ten for each person in each account, which is the limit of the server. The title of the page is the name of the open one.

1. **Switching.** With two or more, all of them are above the cards, the oldest first: a list, "Painel aberto" †, on a phone, and links in a line from 768 px. Both work by keyboard. With one or none there is nothing to choose, and nothing is shown.
2. **Address.** `painel` keeps which one is open: loading again, "Voltar" of the browser and a saved link open the same. An address without it, or with one that is not of the person any more, opens the one that opens first.
3. **"Novo painel"** † is there also for who has none. "Começar com" † has a block for each ready arrangement, one for a copy of the open panel and "Vazio" †. Each has a small drawing made from the arrangement itself: the places and sizes of its cards, with the drawing of each chart. Below, the names of the cards that come.
4. **Ready arrangements,** made only of cards that exist, and only the ones of the areas that the person opens:

| Name | Cards |
|---|---|
| "Visão geral" † | the ready panel |
| "Dinheiro do mês" † | "Receitas", "Gastos", "Resultado", "Quanto sobra de cada receita", the invoice of the credit card that is due first, "Receitas e gastos por mês", "Gastos por categoria" and "Receitas por categoria" |
| "Vendas e clientes" † | "Negócios fechados", "Clientes novos", "Negócios abertos por etapa", "Negócios fechados por mês", "Perdidos por motivo" and "Clientes por origem" |
| "Imóveis" † | the four numbers of the rentals, when the person opens them, "Imóveis por situação" and "Negócios abertos por etapa" |

5. **Name.** It comes from the arrangement, with a number when it is already taken, until the person writes another. Up to 60 characters. Two may have the same name when the person wants it.
6. **Book.** With more than one, "Livro" says of which book are the cards of the arrangement. A copy keeps its own books, and "Vazio" has none.
7. **Copy.** It has everything that is saved in the open panel, except a card of a newer version and what calculates with it, which the server does not save.
8. **"Opções"** †, only for a panel that is saved: its name; "Abrir este painel primeiro" †, with two or more; and "Excluir painel" †, after a question with its name. Without any other, the ready panel comes back, and the question says so. With a card of a newer version the name cannot be changed, and the field says that the card is taken out in "Editar painel".
9. **Which one opens first** is kept in the browser, and not in the account: the server has no field for it, and a migration for only this was avoided. The page says "neste aparelho" †. Without a choice, or when the chosen one was erased, it is the oldest. A browser that keeps nothing opens the page all the same, and says "Este navegador não guardou qual painel abre primeiro." †
10. **What is not saved is safe.** While a panel is edited, the list, "Novo painel" and "Opções" are not there. "Voltar" of the browser changes only the address: the editing goes on, of the same panel. "Pronto" stays in it, and "Cancelar" opens the one of the address. A sheet with something typed asks before closing.
11. **The limit.** With ten, "Novo painel" says so and has no form. When the tenth was made in another place, the server refuses, its text is shown and what was typed stays.
12. **Without an answer,** the second try looks for a panel that was not there before the first, equal to what was sent, and makes no second one. When the person changed the name meanwhile, that panel takes the new name.
13. **Changed in another place** (409): the name is not saved, "Recarregar" reads the panel again and what was typed stays. A panel erased in another place is a success for "Excluir painel". For its name it is not made again: "Este painel foi excluído em outro lugar." †, and the one that opens first is shown. Only "Pronto", which has what was arranged, makes it again.
14. At 360 px, and at 320 px with the text at 200%, nothing is cut. Light, dark and keyboard have no axe violation.

### Not here

Panels shared between people, another order for the list, and new kinds of card.

## "Baixar em planilha" †

A button in the corner of each card that has numbers, also with a formula, and not while editing. On a phone, not in a card of one number. The file is a CSV for Excel in Portuguese, written at the click from what is on the screen and kept nowhere. A part without a value is an empty cell. After an empty line, out of the table, it says "Período: dezembro de 2026." † and, for Financeiro, "Só o efetivado." † and, with more than one book, "Livro: Pessoal" †; of Imóveis, which ones were counted, as in the card. Of a credit card it always says the credit card and the book, and the invoice: "Fatura de janeiro de 2027, aberta. Fecha em 05/01/2027 e vence em 12/01/2027." † or, of the limit, "Limite: R$ 8.000,00." † The name of the book and of the credit card are never in the name of the file. **Limit:** a card with a formula has no period of its own, and its file says none.

## A part without a value

A month or a part may come without a value, which is not zero: it says "Ainda sem valor" in the bars and in the table, the ring becomes bars, and the sentence of the chart leaves it out. The card of properties says which ones it counts: "Todos os imóveis da imobiliária." † or "Só os imóveis em que você é o captador." †, and nothing in an individual account.

## Layout

A grid of twelve columns and steps of 40 px (2.5rem, with the gap). A card has from 3 to 12 of each. From 1280 px the width is the chosen one; from 768 px a card has half of the line, or the whole when it has more than 6; on the phone, the whole. What was chosen for a computer is kept.

- **Smallest:** a number, 3 × 4; a formula, 3 × 3; a chart by month, 4 × 7; bars, ring and table, 4 × 5; the invoice of a credit card, 4 × 5, and its limit, 3 × 5. A smaller size that was saved is shown with the smallest one.
- **What is in a card may make it taller** than what was chosen, as a long list of parts or large text: nothing is cut. A table is as tall as the card, and its rows scroll.
- **With large text on a phone** a number is smaller than twice its size, as in Resumo, so that it stays inside its card. In a card of one number, hundreds of thousands fit in one line; a longer amount breaks in two. In a card of a quarter of the line of a computer, an amount from a million reais on is written smaller, and fits in one line up to hundreds of millions.
- **One number on a phone** is in a line: its name and period at the left, the number at the right. In the ready panel, which nobody arranged, it is as tall as its text. In a saved panel the height of the person counts. It has no "Baixar em planilha" there, only from 768 px.
- **The place is the order.** Each card goes after the one before, in the same line or below, and never back to fill a hole: what is seen is in the order in which it is heard, and no card is alone in the middle of nothing.

At 320 px with the text at 200% nothing is cut. The axis of the amounts takes the room that its text needs. With large text on a phone it is not there: the amounts are in "Ver em tabela" and at the touch of a month, and the months are written every second or third, never one over the other.

## Limits

- The numbers of a card and of the page it comes from may differ for a moment: the panel does not read again by itself.
- For the cards that come next: a customer counts once, by the origin of the registration, while the filter of the list also looks at the later contacts and may find more; and lost deals without a day are told apart from the ones of each month.
