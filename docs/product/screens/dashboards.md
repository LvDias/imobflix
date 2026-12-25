# Panel (`/painel`)

The numbers of the work of a person on one page. Who never assembled one gets the **ready panel**, the same for everyone, and changes it in "Editar painel" †. Texts marked † wait for the owner of the product.

## Menu

"Painel" † comes after "Início". On the phone it is in "Mais", and takes a direct place only when the role cannot open the four usual ones.

## Cards of the ready panel

| Card | Reads | Period | Drawn as | Width |
|---|---|---|---|---|
| "Receitas" † | income of the book | this month | number | 1 |
| "Gastos" † | expenses of the book | this month | number | 1 |
| "Resultado" † | income less expenses | this month | number | 1 |
| "Quanto sobra de cada receita" † | the formula `=SE([Receitas]=0; 0; [Resultado]/[Receitas])` | | percentage | 1 |
| "Receitas e gastos por mês" † | both | this year | columns | 2 |
| "Gastos por categoria" † | expenses | this month | ring | 2 |
| "Negócios abertos por etapa" † | how many | now | bars | 2 |
| "Negócios fechados por mês" † | how many | this year | columns | 2 |

- Who does not open Financeiro (`finance:access`) or Negócios (`customer:read`) gets the panel **without** those cards, and nothing is asked about them. With neither: "Nada para mostrar no painel." †
- Money of Financeiro is only what was settled, and the line of the period says so in each card: "Dezembro de 2026 · efetivado" †. "Resumo" has numbers with the same names that also add what is pending.
- **Book:** one at a time, chosen in "Livro" when there is more than one; `livro` in the address, as in Financeiro. A book that is not in the list opens the first one. Without any book: "Os números do Financeiro aparecem aqui quando você tiver um livro." † and "Abrir Financeiro".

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
- **By month** a card may be columns, lines, area or a table; **by part**, bars, ring or a table; and a number may become the months of a year. Lines are straight between the months, and two areas are not summed.
- **Columns, lines and area** have "Ver em tabela", as in Financeiro, and a sentence for screen readers with the highest month. The library of charts is downloaded only when the chart is seen; if its file does not come, the table still has the numbers.
- Income and expense keep the colours of Financeiro.

## Editing

"Editar painel" † puts a bar at the top, which goes along with the page: "Pôr cartão" †, "Cancelar" and "Pronto" †. Nothing is saved before "Pronto", and "Cancelar" or another page asks first: "Descartar as mudanças do painel?" †

- **On each card:** drag it by the handle, or "Mover para antes" and "Mover para depois" †, which do the same for the keyboard and for who hears the page; "Ajustar" † and "Tirar" †.
- **"Ajustar cartão":** the title, how to show it, the period, the book when there is more than one, the width on a computer (a quarter, half, three quarters or the whole line) and, for the columns by month, the height. Only what changes something for that card is there.
- **"Pôr cartão":** what the person opens, by area. The card goes to the end, with the book that the panel already uses. At most 24 cards of numbers.
- **Numbers while editing:** the ones already read stay. A card that is new, or that asks for something else, says "O número aparece quando você tocar em Pronto." †: each reading counts for the limit of a minute, and an arrangement half done would spend them.
- **A formula is written, not calculated**, so that a heavy one can always be changed. A card that a formula uses leaves with the formula, after a question that names it: the server refuses a formula that cites a card that is not there.
- Without a change, "Pronto" sends nothing.
- **"Voltar ao painel pronto"** †, below the cards and only for who already saved one, erases the panel of the person after a question. It does not wait for "Pronto". A second try after a lost answer finds nothing to erase, and that is a success.

### The formula

"Criar com fórmula" †, first in "Pôr cartão", and "Ajustar" on a card that already has one. At most 30.

- **"Fórmula":** starts with "=". The names of the cards, the columns after a point and the functions are offered while the person types; arrows and Enter choose, and the first Escape closes only the list. "Usar um cartão" †, "Exemplos prontos" † and "Funções" † put the same by touch, where the cursor is. An example is only there when the panel has its cards.
- **"Como vai ficar"** †: the result, calculated after a pause of the typing and with the ceiling of the panel. With a card that was not read yet: "A conta usa um cartão que ainda não foi lido. O resultado aparece quando você tocar em Pronto." †
- What is wrong is said below the field, in the words of the engine. A formula that cannot be read does not enter the panel. One that only has no result now, as a division by zero, does, and the card says why.
- **A percentage beside money, a count or a number above 1 is refused** (`lib/formula/percent.ts`): `[Receitas]-10%` would take ten cents, as in a spreadsheet. The sentence brings the formula that takes a tenth. The same when it comes from a card shown as a percentage, from `SE`, or inside `SOMA`. And a percentage compared with a number above 1 without "%": `[Margem]>30` is never true, because 40% is 0,4. "Para comparar com 30%, escreva 30%." † The same with a card that is money or a number, as a goal written `=30`: "Para comparar uma porcentagem com [Meta], esse cartão precisa mostrar uma porcentagem, como 30%." † Money divided by money may be a margin or how many times, so `[Resultado]/[Receitas]>30` is calculated, with a notice: "Se 30 é uma porcentagem, escreva 30%." † It also shows when the 2 of "more than twice" is meant. Percentage with percentage is accepted, and so are 0 and 1. Money divided by a count is still money: `[Receitas]/[Negócios]-10%` is refused too. Limits: one card divided by another of the same unit is not known to be a percentage, so `[Receitas]-[Resultado]/[Receitas]` passes; nor is what comes from `10%*2` beside a number of 100 or more.
- `SOMASE` says when no row has the text, also with `<>`, where a wrong name adds everything. The three characters that nobody sees (U+200B, U+2060, U+FEFF) leave a text between quotes, and do not tell two texts apart.
- **A comma before exactly three digits** is read as a decimal, and the result says it: "Lemos 40,000 como 40. Para 40.000, escreva 40000." † Not for `0,125`, nor before `%`, nor with four digits or more before the comma: nobody writes thousands like that.
- Limits, as in a spreadsheet: `SOMA(10,20)` adds only 10,20, because the comma is of the decimals; and money added to a count gives a number, without a word. "Funções" says both.
- **"Mostrar como"** †: money, number or percentage. Until the person chooses, it follows the formula: money divided by money is a percentage, also between parentheses, and so is a count divided by a count. What cannot be told is a number, and never money.
- "Título", with "Não escreva nome de pessoa." †, and the width.
- It is saved with the codes of the cards and shown with their names of now: a card that changes its title breaks nothing.

### Saving

- The first saving makes the panel of the person, and from then on the ready one is not shown. The book is of each card, and "Livro" leaves the top of the page; with more than one book, each card says its own.
- **Changed in another place** (409): "Nada foi salvo: este painel mudou em outro lugar." † with "Recarregar". The version is the one of when the editing began, and not of a later reading.
- **While it is sent**, the cards, "Pôr cartão" and "Cancelar" stand still: a change made then would be lost without a word.
- **Without an answer:** "Não deu para confirmar se o painel foi salvo." † On the second try the page reads the panel first: if it is already the one that was sent, it is done, and no second panel is made. If the person changed something meanwhile, what they had sent before is not a change of somebody else.
- **After a lost answer,** "Pronto" sends even when everything is back to how it began, and "Cancelar" reads the panel again and says "O último envio pode ter sido salvo." †
- **Limit:** two devices that make the first panel at the same instant make two, and the page shows the older one.
- A card of a newer version of the site only offers "Tirar": the server does not save a panel with it.
- The code of a new card is short (`c9`), because a formula cites cards by their codes and has a ceiling.

### Not here

One panel for each person, although the server keeps up to ten; and the ready arrangements to choose from.

## "Baixar em planilha" †

A button in the corner of each card that has numbers, also with a formula, and not while editing. The file is a CSV for Excel in Portuguese, written at the click from what is on the screen and kept nowhere. A part without a value is an empty cell. After an empty line, out of the table, it says "Período: dezembro de 2026." † and, for Financeiro, "Só o efetivado." † and, with more than one book, "Livro: Pessoal" †; of Imóveis, which ones were counted, as in the card. The name of the book is never in the name of the file. **Limit:** a card with a formula has no period of its own, and its file says none.

## A part without a value

A month or a part may come without a value, which is not zero: it says "Ainda sem valor" in the bars and in the table, the ring becomes bars, and the sentence of the chart leaves it out. The card of properties says which ones it counts: "Todos os imóveis da imobiliária." † or "Só os imóveis em que você é o captador." †, and nothing in an individual account.

## Layout

One column on the phone, two from 768 px and four from 1280 px. At 320 px with the text at 200% nothing is cut. The axis of the amounts takes the room that its text needs. With large text on a phone it is not there: the amounts are in "Ver em tabela" and at the touch of a month, and the months are written every second or third, never one over the other.

## Limits

- The numbers of a card and of the page it comes from may differ for a moment: the panel does not read again by itself.
- For the cards that come next: a customer counts once, by the origin of the registration, while the filter of the list also looks at the later contacts and may find more; and lost deals without a day are told apart from the ones of each month.
