# Conciliação (`/financeiro/conciliacao`)

Uses `phase-3-shared.md`.

## Purpose

Find the PJ withdrawals and contributions that have no matching entry in the PF book, which happens with imported data, and pair them.

## Page

- `h1` "Conciliação"; description "Cada retirada ou aporte da empresa deve ter o outro lado no livro pessoal."
- In place of the single book picker: "Livro da empresa" (`?livro=`) and "Livro pessoal" (`?pessoal=`). Year only (`?ano=`).
- **Summary**, a `<dl>` for the year: "Retiradas da empresa", "Aportes na empresa", "Com par", "Sem par ({N})", each with its amount.
- **Two lists**, chosen by a pair of links with `aria-current`: "Sem par ({N})" and "Pareados ({N})" (`?ver=pareados`).

### Without a pair

Each PJ entry, oldest first: date, description, "Retirada" or "Aporte" with icon, amount. Under it, one of:

- **Suggestions** ("Mesmo valor, até 5 dias de diferença"): PF entries, nearest date first, with date, description, category and day difference ("2 dias depois"), each with "Parear". The first 3, and "Ver mais 17" † shows the others, with the focus on the first of them. For a withdrawal, only Receita or Aporte entries; for a contribution, only Gasto or Retirada. Investimento and Resgate are never suggested, nor offered as "Categoria" in "Criar o lado que falta".
- **None:** "Nenhum lançamento parecido no livro pessoal."

And always: "Criar o lado que falta". Sheet with the amount and date fixed as text, "Categoria" in the PF book (prefilled as in transfers), "Conta bancária (opcional)" and "Descrição". Text: "Cria uma receita de R$ 5.000,00 em Pessoal e liga os dois." (or "um gasto", for a contribution).

"Parear" needs no confirmation, because it can be undone: toast "Lançamentos pareados." with "Desfazer".

Pairing changes no total. When the dates differ: "As datas são mantidas até alguém editar a transferência." A person who knows the PF entry is there but is outside the 5 days or has another amount corrects the entry first; the page says so under the list: "Não achou o par? Confira a data e o valor do lançamento no livro pessoal."

### Paired

Both sides, date and amount of each, and "Desfazer par". `ConfirmDialog` "Desfazer o par?", "Os dois lançamentos continuam, cada um no seu livro.", "Desfazer par". It is the same for a pair that began as a transfer, because pairing makes a transfer (criteria 67 and 68).

## Layout

- **360 px:** each PJ entry is a card; its suggestions sit under a divider, with "Parear" full width in each.
- **≥ lg:** two columns per row, PJ on the left and PF on the right, with headers "Empresa" and "Pessoal" ("Outro lado" in Pareados, because the pair may be in any book).

## States

- **Loading:** 3 skeleton cards.
- **All paired:** `CircleCheck`, "Tudo conciliado em 2026", "Nenhuma retirada ou aporte sem par."
- **No withdrawal or contribution in the year:** "Nenhuma retirada ou aporte em 2026." In the current year, also the button "Ver 2025" †, which opens the year before: in January what is unpaired is still there.
- **No access to a PF book:** "Para conciliar, você precisa ter acesso a um livro da empresa e a um pessoal." Titular without a PF book: the same, plus "Criar livro pessoal".
- **The PF entry has just been paired elsewhere (409):** "Este lançamento já tem par." and the suggestions reload.
- **Error:** "Não foi possível carregar a conciliação."

## Keyboard

After pairing, the focus goes to the next entry's heading, or to the list heading at the end. "Parear" is named "Parear com {descrição}, {data}".
