# Screen: Taxas de aluguel (P4c2)

Rules: `../rentals-monthly.md`, 27 to 27.14. Address: `/financeiro/taxas-de-aluguel`. Only with `rental_fees_enabled`, which an agency never has. Every text is † until the product owner reads it.

## Where it is

- "Taxas de aluguel" in "Mais em Financeiro", after "Comissões", with the number of what waits (A revisar and Pendências). Without the switch there is no item, and the address is "Página não encontrada", as Aluguéis do mês does.
- Who sees it: as Comissões, whoever opens a company book, or manages the books.
- Title "Taxas de aluguel", description "A sua taxa e a comissão das locações que você administra."

## Page

- Four views, in one select at every width: "A revisar (2)", "Pendências (1)", "Confirmadas", "Descartadas". The view and the page are in the address (`ver`, `pagina`).
- Under A revisar: "Ficam fora de todos os totais até você confirmar. O aluguel, que é do proprietário, nunca aparece aqui."
- One card for each review, at every width: "Taxa de administração" or "Comissão da locação" as the title; "IM-0042 · janeiro de 2027"; "Recebida em 10/02/2027"; the amount. Of a rental that was removed, "Taxa da locação" and "Locação removida".

| View | In the card | Buttons |
|---|---|---|
| A revisar | | "Confirmar", "Já está no Financeiro", "Descartar" |
| Pendências | "O valor mudou na locação" (icon and text); "Você confirmou R$ 150,00 e agora é R$ 0,00. Diferença: − R$ 150,00."; "O lançamento não mudou. Corrija ou exclua no livro e marque como resolvida." | "Ver lançamentos" (when it has a book), "Marcar como resolvida" |
| Confirmadas | "Livro: Empresa", or "Você disse que já estava no Financeiro."; "O lançamento foi excluído no livro." when it has no entry there any more | "Ver lançamentos" (when it has a book); "Restaurar", without an entry in the book and while it is worth something |
| Descartadas | "Não entra no Financeiro." | "Restaurar", toast "Taxa de volta em A revisar." |

"Ver lançamentos" opens the book in the month of the entry.

## Sheet "Confirmar taxa"

1. The title of the card and the amount, which does not change here: "O valor vem da locação. Se estiver errado, corrija o mês em Aluguéis do mês."
2. "Livro", only the company ones; "Categoria", only of Receita; "Data", with the day of the record and "O dia em que o dinheiro ficou com você."; "Conta (opcional)", when the book has accounts.
3. "Cria 1 receita efetivada no livro Empresa." Button "Confirmar taxa". Toast "Taxa confirmada."

- **Similar income (409):** the question of Comissões, in its words for a fee: "Este dinheiro já está no livro?", the income found, "É esta taxa" (closes the review as "Já está no Financeiro") and "É outro dinheiro" (confirms, or asks about the next one). It names the book of the income, which for a removed record of the same month may be another one. When the amount is not the one of the fee: "O valor no livro é outro: se for esta taxa, corrija o lançamento depois."
- **Another amount by now, or answered by somebody else (409):** the shared pattern, nothing was saved and the list is read again.
- **Another of the same rental is wrong in the book (409):** "Antes, resolva a pendência desta locação: outra taxa dela foi confirmada com um valor que mudou." When that one is in a book the person does not open: "Esta taxa não pode ser confirmada agora. Fale com o titular da conta."

## Questions

- "Já está no Financeiro": "Você já lançou esta taxa?", "Ela sai da lista e nada é lançado. Se o valor mudar na locação, você é avisado aqui. Você pode restaurar em Confirmadas.", "Já está no Financeiro". Toast "Marcada como já lançada."
- "Descartar": "Descartar a taxa?", "Ela não entra no Financeiro. A locação não muda. Você pode restaurar em Descartadas.", "Descartar taxa". Toast "Taxa descartada."
- "Marcar como resolvida": "Marcar como resolvida?", "Os lançamentos ficam como estão agora.", "Marcar como resolvida". Toast "Pendência resolvida."

## States

- Loading: 3 skeleton rows. Error: "Não foi possível carregar as taxas."
- Empty: "Nenhuma taxa para revisar", "Quando você registrar um recebimento de aluguel, a sua taxa aparece aqui em alguns segundos."; "Nenhuma pendência."; "Nenhuma taxa confirmada."; "Nenhuma taxa descartada."
- Without a company book: "Você precisa ter acesso a um livro da empresa para ver as taxas." For who manages the books, "As taxas entram num livro do tipo Empresa (PJ)." and "Criar livro", which comes back here with the new book.
- Focus: after a question, the next card, or the title of the list. After the sheet, the button that opened it.

## Elsewhere, only with the switch

- The control of the months, "Registrar taxa", the deduction of the brokerage, the form of the rental and the import: the texts of 27.10.
- An entry with this origin has the mark "Taxa de aluguel" in Lançamentos, and is changed there as any other.
