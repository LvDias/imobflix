# Screens: the month of a rental (P4c1)

**Status, 2026-12-25: approved to build by the product owner.** Rules: `../rentals-monthly.md`; "R 19" is criterion 19 there. Contract screens: `properties.md`, "Locação" (P4a), whose words, sheets, permissions and patterns hold here. Every text in Portuguese is †. The contract of the API is the backend's and wins: "What the API answers" is a request, not a contract.

The texts follow the decisions of the product owner of 2026-12-25, at the end of the rules.

**The API calculates everything (R 38).** The screen shows amounts, situations and dates as they come, and adds nothing up.

## Who sees it

| Who | Sees |
|---|---|
| `customer:document` | months, "Aluguéis do mês" and the notices, only to read |
| and also `property:write` ("both", below) | the buttons too |
| only `property:read`, or the routes answer 404 | nothing, not even that the control exists. Nothing is requested without `customer:document` |

No name of a person outside the property page and its sheets: never in "Aluguéis do mês", Início, a URL, a tab title, a toast or a notice.

## 1. Turning it on

In "Locação", after the contract and before "Arquivos", only in one managed by the broker, not temporada, that has no control yet:

- `h4` "Meses", under the `h3` of the rental. "Acompanhe o que foi recebido, o que está atrasado e o que falta repassar." + "Controlar o mês a mês" (`outline`, with both).
- Without `property:write`: "O controle mês a mês não está ligado."
- Also in an ended rental, to record its last months.
- Right after "Registrar locação" of such a rental, the sheet below opens by itself, once, with one more line under its title: "A locação já está salva. Com o controle, você acompanha o que recebeu, o que está atrasado e o que falta repassar. Se preferir, feche e ligue depois, em Meses." † When the tenant pays the landlord, the middle one is "Com o controle, você acompanha cada mês e o que está atrasado." † Closed, the rental stays saved and the focus goes to "Meses", beside the button. It does not open when the control cannot be read, nor over something that the person opened meanwhile. Turning the control on is still a choice of the person: without it, the rental is not in "Aluguéis do mês" nor in the late notices.

**"Controlar o mês a mês",** `FormSheet`. First line: "O sistema guarda o que você registrar. Ele não movimenta dinheiro nem emite boleto."

1. "A partir de qual mês?": month and year, filled with the current one, or with the last month of an ended rental. "Os meses anteriores não aparecem."
2. "O aluguel que vence em fevereiro é de qual mês?" †, radios, nothing chosen: "De janeiro" †, with "Cobra o mês que terminou." † (`previous`); "De fevereiro" †, with "Cobra o próprio mês." † (`current`). With the second: "A lei só permite cobrar adiantado em alguns casos. Confira o contrato." **[confirmar]** It does not block.
3. Only for each amount that the contract has: "Quem paga o condomínio?" and "Quem paga o IPTU?", radios, nothing chosen: "O inquilino paga direto", with "Fica fora do valor do mês."; "Vem com o aluguel", with "Soma ao que o inquilino paga para você." or, in the second way, "Soma ao que o inquilino paga ao proprietário.".
4. By who receives. Through the account: "O aluguel de um imóvel de outra pessoa, quando passa pela sua conta, não é receita sua. No Financeiro, lance só a sua taxa e, se houver, a comissão da locação." † Straight to the landlord: "O controle não lança nada no Financeiro. Quando receber a sua taxa ou a comissão da locação, lance lá só se ela não veio pelo extrato." †

- "Começar controle" / "Salvando…". Toast "Controle mês a mês ligado." Focus on the title "Meses".
- Required: "Informe o mês.", "Escolha qual mês o vencimento cobra.", "Escolha quem paga o condomínio.", "Escolha quem paga o IPTU." A month before the start or after the end: the message of the API, in the field.
- Turned on in another tab (409): the shared pattern, and the sheet closes to the months that exist.

**"Ajustar controle"** (`ghost`, with both, beside the title): the same sheet, filled, "Salvar". Toast "Controle ajustado." Under the title: "Vale para os meses sem registro. Os que já têm registro não mudam." **When an answer of 3 is another one,** also "Quem paga muda a partir de qual mês?" † and the months that change, both as in section 7. While any record is there, not removed, 2 is only text, "O aluguel que vence em fevereiro é o de janeiro. Para mudar, remova antes os registros dos meses." †, and a first month that would hide a record is refused in the field, with the message of the API. There is no button to turn it off: "Você administra este aluguel?" at no stops it.

**A charge of the contract without who pays it:** an `Alert` above the months, "O condomínio está fora do valor dos meses, porque falta escolher quem paga." †, "O IPTU está…" † or "O condomínio e o IPTU estão…" †, and, with both, "Escolher quem paga" † (`outline`), which opens "Ajustar controle" with nothing chosen in that question. After saving, the focus goes to the title "Meses". Not in a rental that is no longer managed, nor in one with a person anonymized: there nobody can choose any more.

## 2. "Meses", in the rental

Newest first, the last three, then "Ver todos os meses (14)", which loads the rest in the same list, 12 at a time with "Carregar mais", and puts the focus on the first new one.

**Row,** a button that opens the month (`aria-expanded`): "**Janeiro de 2027**", badge of the situation, "R$ 2.500,00 · vence em 10/02/2027". A second line only with what is missing:

| Case | Badge | Second line |
|---|---|---|
| Before the due date | "A vencer" (neutral) | "Faltam R$ 1.000,00", only when part was paid |
| Late, and the first line says "venceu em 10/02/2027" | "Em atraso" (warning, with icon) | "Há 12 dias. Faltam R$ 1.000,00" / "Há 1 dia. …", with `late_cents`, the same as in the sum "Em atraso" |
| Late, second way | "Em atraso" | "Em atraso há 12 dias" †, and "Taxa a receber" when there is one: there, `late_cents` is only the fee |
| Paid, with money to pass on | "Pago" (success) | "A repassar: R$ 2.250,00 em 15/02/2027" |
| Paid, second way, with fee to receive | "Pago" | "Taxa a receber: R$ 250,00" |
| Paid, all done | "Pago" | none |
| Given up | "Dispensado" (neutral) | none |
| To check (`is_to_check`): the rental ended and its contract asks less than the month has | "A conferir" † (warning), **before any situation**, or it would say "A vencer" or "Pago" | the ones of its situation, starting with "Pago" when it is, or "Em atraso há 12 dias. Faltam R$ 971,43" † when late, which is what is missing **by the contract** (`late_cents`), so that nobody asks for more. `missing_cents`, of the amount kept in the month, is only the most that a receipt takes. Without the number of the contract (not late, or paid straight to the landlord) nothing says "Faltam" nor "Falta pagar" here; and always "A locação acabou e, pelo contrato, este mês vale menos." † |
| Advanced | the one it has | "Você adiantou R$ 2.250,00" |
| Paid in excess | "Pago" | "Pago a mais: R$ 1.428,57" |

Late and to pass on at once: both, late first. In a due date on a weekend: "vence em 10/04/2027, sábado". Never only the color: the badge has the word.

A month to check whose day is over says "venceu em", also when it is not late. Open, "Pelo contrato, este mês seria…" says how much it would be, and "Usar este valor" settles it; so does "Mudar valores do mês".

**Order, in an open month:** the amounts, the notice that the contract changed, the buttons, who to write to, and "De onde vêm os valores" †, closed, whose line names what is inside, without amounts: "Aluguel · Condomínio · IPTU · Taxa de administração". Only what explains an amount goes there: "Aluguel" with its parts, "Condomínio", "IPTU", "Taxa de administração", "Descontos do repasse" and "Devolvido ao inquilino". What asks for something, and the sentence that changes how it reads, stay on sight.

**Open month,** in `Values`, only what exists, in this order:

- "Aluguel", and in a partial month, under it, "16 de 31 dias de R$ 2.500,00"; in the month of an adjustment, one line for each part, as the API sends them. "Condomínio", "IPTU"; "Valor do mês"; "Vencimento".
- "Recebido", or in the second way "Pago ao proprietário"; "Falta receber" / "Falta pagar", which in a month to check is there only with the number of the contract (`late_cents`, late and through the account), with "Pelo contrato" † below. "Registrar recebimento" starts with the same amount there, and otherwise says what the contract asks and starts empty; "Multa e juros".
- First way: "Taxa de administração", with "Já descontada: R$ 150,00" while the month is not paid whole; "Descontos do repasse"; "Repassado", with "R$ 1.000,00 para {nome}, que saiu da locação" † for each one who left; "A repassar", with "até 15/02/2027".
- Second way: "Taxa de administração", "Taxa recebida", "Taxa a receber". Nothing about transfer or deduction. While late: "Confirme com o proprietário se o aluguel foi pago."
- "Pago a mais", which is only what was not returned yet, and "Devolvido ao inquilino". "Recebido" is all that the tenant paid; "Falta receber" already counts what went back, as the API sends it.

**Buttons,** with both. One is `default`, the next thing to do: the receipt while something is missing, then the transfer (or the fee), and none when all is done. In a month to check whose contract is already covered by what was paid, it is "Usar este valor", because another receipt or a transfer would be of an amount that nobody owes. The others are `outline`; from the fourth on, in "Mais ações".

**A late month, first way** (`late_tenants`): after the buttons, for each tenant that the person may open, the name, the number and "Escrever no WhatsApp" (new tab, the name in the accessible name), with this text: "Olá, {primeiro nome}! Aqui é {nome}. Podemos conferir o pagamento do aluguel de janeiro de 2027? Se já pagou, me mande o comprovante, por favor." † {nome} is whoever is signed in. It is also true for who paid only a part. It never says that the rent is late, an amount, days, a penalty, the address or the landlord: somebody else may read it. A company, or a name whose first word has fewer than two letters, reads only "Olá!" †. Under them, and read with each link: "A conversa abre com o texto pronto: leia antes de enviar. Evite mandar à noite, aos domingos e em feriados." † Nothing is recorded and nothing says that it was sent. **Limit:** the tenants are the ones of today. After a correction that changes who the tenant is, an old month in arrears asks the new one about a rent that was not theirs. With real customers, only after the answer of the lawyer (B12).

| Button | When |
|---|---|
| "Registrar recebimento" / second way "Registrar pagamento" | something missing. In a paid month it stays, always in "Mais ações", for a penalty or interest paid after the rent (R 12) |
| "Registrar repasse" | first way, and not dismissed |
| "Registrar desconto" | first way, and not dismissed |
| "Registrar taxa" | second way, with fee or brokerage to receive |
| "Registrar devolução" | paid in excess |
| "Mudar valores do mês" | not dismissed |
| "Dispensar o mês" | nothing recorded, of any kind (R 10) |
| "Desfazer dispensa" | dismissed |

**The contract changed after something was recorded** (R 7), an `Alert` inside the month: "Pelo contrato, este mês seria R$ 2.620,50. Aqui está R$ 2.500,00." + "Usar este valor" (with both). `ConfirmDialog` "Usar R$ 2.620,50 neste mês?", "A taxa e o repasse são calculados de novo. O que você já registrou continua.", "Usar este valor". Toast "Valor do mês alterado." **When the total is the same, the text names what differs,** one line for each: "Pelo contrato, a taxa deste mês seria R$ 300,00. Aqui está R$ 250,00.", and the same with "o aluguel", "o condomínio" and "o IPTU". The question is then "Usar os valores do contrato neste mês?", with those lines before the rest. By the contract the month would not exist: "Pelo contrato, este mês não teria aluguel. O que foi pago passa a ser pago a mais.", and the question is "Deixar este mês sem aluguel?" †. In the second way there is no transfer: here and in "Remover", "A taxa é calculada de novo." †

**"Registros do mês",** under it, newest first: "Recebido · R$ 1.500,00 · 10/02/2027", with "e R$ 60,00 de multa e juros"; "Repassado para {nome} · …"; "Desconto: Condomínio · …"; "Taxa recebida: Administração · …"; "Devolvido ao inquilino · …"; "Valores alterados: aluguel de R$ 2.500,00 para R$ 2.400,00"; "Mês dispensado"; and "O mês voltou a valer". Late charges alone: "Recebido · R$ 260,00 de multa e juros · 12/03/2027". Each with "por {autor}, 11/02/2027 às 14:32". A removed one stays, crossed out and with the word "Removido", without for whom it was. "Remover" on each active one.

**States**

- Loading: three rows of skeleton. The contract is already on the screen.
- Failed: "Não foi possível carregar os meses." + "Tentar novamente", only in this block.
- On, with no month yet, which is only when the first one is two months ahead or more: "O primeiro mês é março de 2027. Ele aparece aqui um mês antes."
- No longer managed: "Você não administra mais este aluguel. Dá para completar os meses que já têm registro."
- A party was anonymized: "Os dados de uma pessoa desta locação foram apagados. Os meses ficam só para leitura." No button.
- Refused, 403 or 404: what was read leaves the screen and the memory, as in the rest of the property.

## 3. Recording

Five `FormSheet`s with one shape: the title, a line with the code of the property and the month ("AP-012 · janeiro de 2027"), what is missing, day, amount, button. "Para quem", "Motivo do desconto" and "Tipo" come before the amount, because they change what is proposed. **Day:** filled with today, not after it. **Amount:** money field, selected when it gets the focus, so that typing replaces what was proposed.

| | Recebimento | Repasse | Desconto | Devolução | Taxa (second way) |
|---|---|---|---|---|---|
| Title | "Registrar recebimento" / "Registrar pagamento ao proprietário" | "Registrar repasse" | "Registrar desconto do repasse" | "Registrar devolução ao inquilino" | "Registrar taxa recebida" |
| What is missing | "Faltam R$ 1.000,00" | "A repassar: R$ 2.250,00" | "A repassar: R$ 2.250,00" | "Pago a mais: R$ 1.428,57" | "Taxa a receber: R$ 250,00" |
| Day | "Dia do recebimento" / "Dia do pagamento" | "Dia do repasse" | "Dia do desconto" | "Dia da devolução" | "Dia do recebimento" |
| Amount, proposed | what is missing | what is missing | empty | what is left | what is missing |
| Other fields | "Multa e juros (opcional)" | "Para quem" | "Motivo do desconto" | none | "Tipo" |
| Button | "Salvar recebimento" / "Salvar pagamento" | "Salvar repasse" | "Salvar desconto" | "Salvar devolução" | "Salvar taxa" |
| Toast | "Recebimento registrado." / "Pagamento registrado." | "Repasse registrado." | "Desconto registrado." | "Devolução registrada." | "Taxa registrada." |

- **Under every amount:** "Registre só o que já aconteceu. O sistema não movimenta dinheiro."
- **"Multa e juros":** "Não entra no valor do mês. Vai para o proprietário e não tem taxa sua." No suggested number. In the second way, only "Não entra no valor do mês." In a month already paid, it is the only amount, required, without "(opcional)": "O aluguel deste mês está pago. Registre só a multa e os juros." Empty or zero: "Informe a multa e os juros." While something is missing, "Valor" may be zero when there are late charges.
- **"Para quem":** radios with the landlords of today, never who left the rental, already chosen when there is only one. With several, under each one "Já recebeu R$ 1.000,00 neste mês", and "O sistema não calcula a parte de cada um."
- **With the percentages of each landlord** (rules 20.1 to 20.13, only with `transfer_shares_enabled`): under each landlord, "Repasse sugerido: R$ 387,10" †, before what they already received, and the sentence above gives way to "Sugerido pela porcentagem de cada um. Você pode mudar o valor." † Choosing a landlord fills the amount, until the person types one. When they changed after a transfer of the month: "As porcentagens mudaram depois de um repasse deste mês. Confira o valor de cada um." †, and the amount is "A repassar", as without them.
- **"Motivo do desconto",** select, nothing chosen: "Condomínio", "IPTU", "Conserto", "Comissão da locação", "Outro". With the brokerage, the amount is filled with what fits: "Faltam R$ 2.500,00 da comissão. Neste mês cabem R$ 2.250,00.", and the amounts are of the API. No free text: "Outro" has no field.
- **"Tipo"** of the fee: "Administração", already chosen, or "Comissão da locação", only when the contract has it and something is missing. It starts in the brokerage when there is no fee to receive. The amount and what is missing follow the choice, "Faltam R$ 2.500,00 da comissão", until the person types one. The brokerage never lowers "Taxa a receber".
- **The same money in Financeiro,** above "Valor" and with it for the screen reader, never both: with the brokerage, here and in "Motivo do desconto", "Se você fechou esta locação em Negócios, a comissão já está em Comissões: não lance de novo no Financeiro." †; with the administration fee, "No Financeiro, lance este valor só se ele não veio pelo extrato." † **Limit:** these are only words. Nothing here looks at the entries or at the commissions, so who types the money twice counts it twice. With `rental_fees_enabled` both sentences are others (`phase-3-rental-fees.md`).

**Bills in the transfer.** A month with condominium or IPTU, and no deduction yet, says under "A repassar", and with the amount: "Este mês inclui condomínio e IPTU. Se foi você quem pagou, registre o desconto antes do repasse." † Only the ones that the month has. Any deduction takes the notice away, also one for another reason: the API gives their sum, and not what each one was.

**Limits of the money,** all as the rules are today:

- What was advanced to a landlord has no record of its return: only the tenant paying covers it, or removing the transfer. The open month says so, "Se o proprietário devolver, remova o repasse. Se uma parte ficou com ele, registre de novo só essa parte." †, when it has a transfer, the person may remove it and record another, and everyone who received is still a landlord of the rental. Never in the list of months. **Limit:** the transfer recorded again starts with the day of today, and the person puts the true one.
- The amounts that a discount agreed changes in "Mudar valores do mês" do not take the fee along: it is changed by hand, in the same sheet.
- The proportional penalty of the ending is only a calculation: it is in no month, and nobody records it as received here.

**Advanced.** When the API asks for it, for a transfer or a deduction above what there is, the sheet stays open with a tick beside the notice, as the lower rent in "Reajustar": "**Este valor passa do que há para repassar.** O resto vai ficar como adiantado." + "Confirmo que adiantei o resto". The focus goes to the tick. Changing the amount, the day or for whom clears it. With nothing received: "O inquilino ainda não pagou este mês."

**Errors,** beside the field, in the order of the screen, with the focus on the first one:

| Case | Text |
|---|---|
| Empty | "Informe o dia.", "Informe o valor.", "Escolha para quem.", "Escolha o motivo do desconto." |
| Zero | "Informe um valor maior que zero." |
| Day after today | "Use hoje ou um dia que já passou." |
| Receipt above what is missing | "Passa do que falta neste mês. Se houver multa e juros, informe ao lado." |
| Return above the excess, brokerage or fee above what is missing | the message of the API, in the amount |
| Somebody recorded before (409) | "Este mês mudou. Confira o que falta antes de salvar.", with the new amounts on the screen, the focus on the notice, and what was typed kept. What the person did not touch takes the new amount. If the month could not be read, "Conferir" reads it |
| A party was anonymized (409) | the message of the API; the sheet has only "Fechar" |
| No connection, or 5xx before the answer | "Não deu para confirmar se foi salvo. Confira os registros do mês antes de repetir.", with "Conferir", which reads the month again, keeps what was typed, and says "O mês foi atualizado. Confira antes de salvar de novo." †; when that fails, "Não foi possível conferir. Tente de novo." |

Repeating after a lost answer sends the same action, so nothing is recorded twice.

The buttons that save at once, of a month and of a rental, have no sheet: after a lost answer the page is read again, and a notice that stays until "Fechar", or until the next answer about that rental, says "Não deu para confirmar se a mudança foi feita. Confira na locação antes de repetir." †

**Limit:** if the receipt was saved and its answer was lost, whoever reads the month again and then saves with the penalty still typed records that penalty a second time, because the amounts changed and it is another action. The notice says to check, and the records of the month are on the screen.

**After saving:** the sheet closes, the month stays open, the amounts and the badge change, and the focus goes to the button that opened it or, if it left, to the row of the month. The toast has no name, and no amount but the one below.

**The fee is still not in Financeiro.** Two toasts say it, with a second sentence, and stay until "Fechar" †. Only to who has `finance:access`, asked when the answer arrives, and they leave when the person loses a permission or changes role:

- After "Taxa registrada.", of the administration fee: "Ela não vai sozinha para o Financeiro. Se não veio pelo extrato, lance lá." Of the brokerage, nothing more: it may already be in Comissões, and the sheet said so.
- After "Repasse registrado.", when the month is paid and that transfer leaves nothing to pass on: "A taxa do mês, R$ 250,00, ficou com você e não vai sozinha para o Financeiro. Se ainda não lançou, lance lá à mão." † It is the fee of the whole month, said once: at each part, the same money would be entered twice. Not in a month to check, whose fee may still change, nor with no fee.
- Removing a receipt, or the administration fee, the question ends with "Se você já lançou a taxa no Financeiro, confira lá também." †, only for who has `finance:access` and when the month has a fee. Not of a transfer, which does not change the fee, nor of the brokerage.
- Who has `finance:access` can enter it: access to a book means writing in it, and no role only reads. **Limit:** the screen does not ask whether that person has a book yet.
- **Limit:** losing only this property, or only one book, with the same permissions and role, does not take the toast away.
- **Limit,** until P4c2: a month that ends without a last transfer, because it was advanced or a deduction took the rest, does not say it.

**"Remover",** `ConfirmDialog`: "Remover este recebimento?" (or "pagamento", "repasse", "desconto", "taxa", "devolução"), "R$ 1.500,00, de 10/02/2027. O histórico mostra que foi removido. Isso não mexe no dinheiro.", "Remover". With late charges, both amounts: "R$ 1.500,00 e R$ 260,00 de multa e juros, de 10/02/2027." For a receipt, also "A taxa e o repasse são calculados de novo." The question stays open until the answer. Toast "Registro removido." Focus on the row of that record. A receipt already returned to the tenant (409): "Parte deste valor já foi devolvida ao inquilino. Remova a devolução antes.", inside the dialog, which keeps only "Fechar".

## 4. Changing or dismissing a month

**"Mudar valores do mês",** `FormSheet`, filled: "Aluguel deste mês", "Condomínio" and "IPTU" when they come with the rent, "Taxa de administração", in reais. "Muda só janeiro de 2027. O contrato continua igual." "Use para um desconto combinado, um conserto pago pelo inquilino ou para dar o resto por perdoado." "Salvar valores". Under the fee: "Não muda sozinha quando você muda o aluguel." † and, when the contract gives another one over the amounts already saved, "Pelo contrato, com os valores que o mês tem agora, seria R$ 240,00." † Toast "Valores do mês alterados."

- Zero rent: "Para não cobrar nada, use Dispensar o mês." Fee above the rent: "A taxa não pode passar do aluguel do mês."
- Below what was already received, under the field, after the API answers: "R$ 100,00 vão ficar como pago a mais." with the tick "Confirmo o novo valor" and, beside it, "O novo valor é menor do que já foi pago. A diferença fica como pago a mais."

**"Dispensar o mês",** `ConfirmDialog`: "Dispensar o aluguel de janeiro de 2027?", "O inquilino não deve nada neste mês, e ele sai dos avisos. Você pode desfazer.", "Dispensar". Toast "Mês dispensado." With any record: the message of the API. **"Desfazer dispensa"** saves at once: toast "O mês voltou a valer." In both, the focus stays on the row.

## 5. "Aluguéis do mês"

Second link at the top of Imóveis, before "Empreendimentos", only for who may read it: with the three, the last one starts cut at the edge of a phone. With late rents it has their number, "Aluguéis do mês (2)" †, and so has "Imóveis" in the menu ("Imóveis, 2 para ver" for who hears it). It is the reading of "Aluguéis em atraso" of Início, asked once when the site opens and again when a month changes or the person comes back; without this control turned on, never. The filters show their numbers once they arrive. `/imoveis/alugueis`; tab "Aluguéis do mês · {brand}". No new item in the menu.

- `h1` "Aluguéis do mês". "Só os aluguéis com o controle mês a mês ligado."
- **Month:** "Mês anterior", the name of the month, "Próximo mês", as in Financeiro, with "Voltar para este mês" in another one. It goes by the **due date** (R 24): "Vencem em fevereiro de 2027". `?mes=2027-02`. The API says which is the last month, the ones due next month: there "Próximo mês" is off, and keeps the focus.
- **Sums,** a `dl`, not cards to press. On sight: "A receber", "Em atraso" and, only above zero, "Adiantado por você" and "Pago a mais por inquilinos", because that money asks for something. Under them, once: "Do que o inquilino paga direto ao proprietário, conta só a sua taxa." The others are in "Dinheiro dos proprietários e sua taxa" †, or only "Dinheiro dos proprietários" † or "Sua taxa" † when the other does not apply, closed, whose line says them, never added: "De proprietários com você: R$ 2.250,00 · Taxa a receber: R$ 250,00 (pode já estar em Em atraso)" † (the fee only above zero, or when it is the only one there). Without any of the two, the line is not there:

| Name | Under it |
|---|---|
| "A receber" | "Neste mês." |
| "Em atraso" | "De todos os meses." |
| "De proprietários com você" | "Recebido e ainda não repassado, de todos os meses. Confira com o seu extrato." |
| "Taxa a receber" † | "De todos os meses em que o inquilino já pagou ao proprietário. Uma parte pode estar também em Em atraso: não some os dois." † |
| "Adiantado por você" | only above zero: "Já repassado antes de receber." |
| "Pago a mais por inquilinos" | only above zero: "Precisa ser devolvido ou combinado." |

  "De proprietários com você" leaves when no rental goes through the account, and "Taxa a receber" when no tenant pays the landlord. The screen never adds "Taxa a receber" to "Em atraso": the same month may be in both. While there is any month to check, the sentence under the sums goes on with "Dos meses a conferir, só o que falta pelo contrato." †, because the row says what is missing of the amount kept.
- **Filters,** `RadioGroup` as in the lists: "Todos", at first; "Em atraso (2)"; "A repassar (3)"; "Taxa a receber (1)" †; "A conferir (4)" †. The last four are of every month, not only of the chosen one, and the group says so once: "“Todos” é só do mês escolhido. As outras opções são de todos os meses." † `?mostrar=atraso`, `?mostrar=repassar`, `?mostrar=taxa`, `?mostrar=conferir`.
- **Row:** title of the property, code, "Janeiro de 2027", badge, amount and the second line of section 2. The whole row is one link, to that month open in the property (`/imoveis/{id}?locacao={rental}&mes=2027-01`, because two rentals of one property may have the same month), with the focus on its row. An old month comes in one reading, which asks for every month down to it (up to 100). When it is not there any more, "O mês deste link não aparece mais nesta locação." or "A locação deste link não está mais neste imóvel.", in "Locação", takes the focus; when the rental is on a later page, "A locação deste link é mais antiga. Em Locações anteriores, toque em Carregar mais." † Recording is done there. Late ones first, then by due date. 20 per page, `Pagination`.

| Case | Text |
|---|---|
| Month with nothing, also when no rental has the control, which the API does not tell apart | "Nenhum aluguel vence em março de 2027." "Abra o imóvel alugado e, na locação, toque em Controlar o mês a mês. Não achou o botão? Em Mais ações, Corrigir, diga que você administra o aluguel. Temporada não entra aqui." † + "Ver imóveis" (`/imoveis?situacao=todas`, because who has no rental yet has none "Alugado") |
| "Em atraso" empty | "Nenhum aluguel em atraso." |
| "A repassar" empty | "Nada para repassar agora." |
| "Taxa a receber" empty | "Nenhuma taxa a receber agora." † |
| "A conferir" empty | "Nenhum mês a conferir." † |
| Loading | skeleton of the sums and five rows; changing the month keeps the header still |
| Failed | "Não foi possível carregar os aluguéis." + "Tentar novamente". Old sums never stay beside a new month |
| Month in the URL that is not valid | the current one |
| 404 of the routes, or no permission | the shared page "Não encontramos esta página" / "Acesso não permitido" |

## 6. Início

After "Para hoje", each only when it has something, only with `customer:document`. The first 5 of each, and the number in the title:

| Block | Row | Link at the bottom |
|---|---|---|
| "Aluguéis em atraso (2)" | title, "IM-0042 · Janeiro de 2027 · venceu em 10/02/2027, há 12 dias" | "Ver aluguéis em atraso", or "(mais 4)" † after it, → `?mostrar=atraso` |
| "Repasses para fazer (3)" | title, "IM-0042 · Janeiro de 2027 · desde 15/02/2027", or "para hoje" on the day | "Ver repasses", the same way, → `?mostrar=repassar` |

No amount and no name in the rows. The row opens the month in the property. Loading or failing shows nothing. No button to hide them: they leave when it is recorded or dismissed.

## 7. What changes in P4a

- **"Excluir registro"** with something recorded (409): "Esta locação tem pagamentos registrados. Remova os registros antes.", inside the dialog, with "Fechar".
- **"Corrigir",** when who receives, the due day or the management changes, or a charge changes, and there is a control: "Os meses que já têm registro não mudam." **A charge that the contract did not have** asks, under its amount, "Quem paga o condomínio?" or "Quem paga o IPTU?", with the radios of section 1, nothing chosen. Not asked when the rental stops being managed, or already did. Required, with the messages of section 1. When the control could not be read, the question comes with the refusal of the API. **When the fee is over rent, condominium and IPTU** and a charge changes, below them (`role="status"`): "A sua taxa é calculada sobre aluguel, condomínio e IPTU. Ao salvar, ela passa de R$ 250,00 por mês para R$ 298,00 por mês, mesmo quando o inquilino paga direto." †
  - **Another rent, condominium, IPTU or fee** asks at the end of the form, while the rental is managed and the control is on: "O valor novo conta a partir de qual mês?" †, a list with the newest first, filled with the current one, "Dezembro de 2026 (mês atual)" †, and "Os meses anteriores a ele não mudam. Um mês passado que já tem registro não aparece aqui." †
  - **The months that change,** under it (`role="status"`), after each change: "Calculando os meses que mudam…" †, and then "Ao salvar, estes meses mudam:" †, with the months in a row that change the same together: "De outubro de 2026 a dezembro de 2026 (3 meses)" †, "Valor do mês: de R$ 2.500,00 para R$ 2.980,00" † and, when it changes, "Sua taxa: de R$ 250,00 para R$ 298,00" †. Or "Nenhum mês muda ao salvar." † "Salvar correção" pressed before the list is there only shows it, with the focus on it: the next press saves. Not read: "Não foi possível calcular os meses que mudam. Nada foi salvo." †, with "Calcular de novo" † (`outline`), and nothing is saved.
- **The percentage of each landlord,** in "Administração", after "Dia do repasse", only with `transfer_shares_enabled`, two landlords or more and the rent through the account: the group "Porcentagem de cada locador (opcional)" †, with one field for each, "Porcentagem de {nome}" †, and "Usamos estas porcentagens para sugerir o valor de cada repasse. Elas precisam somar 100%. Para três partes iguais, use 33,3334, 33,3333 e 33,3333." † All empty is no percentage. One empty: "Informe a porcentagem de todos, ou deixe todas em branco." † The sum is of the API: "As porcentagens precisam somar 100%. Agora somam 90%." † In the contract, beside the name of each landlord: "60%".
- **"Reajustar" and "Encerrar"** give no notice of months already recorded: the month itself says "Pelo contrato, este mês seria…" (R 7).
- **"Encerrar",** after it: in the notice of the ended rental, "Os meses até 12/02/2027 continuam em Locações anteriores para você completar." †, because the rental moves to that closed list
- **Removing the property** with money to transfer, or paid in excess and not returned (409): the message of the API.
- **Anonymizing,** in the preview: "Ainda há dinheiro a repassar nesta locação. Depois de anonimizar, nada mais pode ser registrado nela.", or, with an excess, "Ainda há dinheiro a devolver ao inquilino nesta locação. Depois de anonimizar, nada mais pode ser registrado nela." With both, both. Under "Dinheiro de locações" †, one line for each rental, read with the field of the name: "Locação do imóvel IM-0042:", or "Locação anterior do imóvel IM-0042:" † when the person is only the owner of today and never in that contract. It refuses nothing and names nobody. Without `customer:document` it says nothing.

## 8. Focus, keyboard and 320 px

- Rows are buttons in a list, 44 px high; the content of the open month is after its button, in a region named by the month. Only the row says the situation: the badge is part of the name of the button.
- Sums and changes of the month are announced once, by the toast; the list is not a live region. Notices of a refusal take the focus only when it was in that sheet.
- `aria-describedby` ties to each amount what is missing, the help and the error. "Mês anterior" and "Próximo mês" keep the focus, and the new month is announced ("Fevereiro de 2027, 8 aluguéis").
- 320 px: month and badge in one line that may wrap, amounts below, nothing cut. `Values` in one column. Up to three buttons, one under the other, at full width; the rest in "Mais ações". The sums in one column, the first three before the list. The filters wrap. No table and no sideways scrolling.
- Playwright at 320, 360, 768 and 1280 px, light and dark, with axe: turning on; two receipts and a transfer; advanced; a late month from Início to paid; an excess returned; removed; the second way; the month recorded elsewhere, a lost answer and a person anonymized meanwhile.

## What the API answers

A request to the backend; the names are its own.

1. For each month: situation, days late, the amounts of section 2, the parts of a partial month, what the contract gives now when it is different, the records, a version, and **what may be done** (record, transfer, dismiss, only read), so that the screen repeats no rule.
2. For the brokerage: what is missing and what fits in this month. For each landlord: what was already transferred in the month.
3. For the page: the five sums, the number of each filter, and rows with id, title and code only.
4. A reason, apart from the text, for each 409: month changed, person anonymized, receipt already returned.
5. A 422 in the confirmation of advanced, separate from the one of the amount.
