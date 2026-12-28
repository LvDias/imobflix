# Catalogue: requests for an address (`/imoveis/catalogo/pedidos`)

**To be built switched off.** Uses `catalogue-shared.md`. Criteria 25 to 30 of `../catalogue.md`. Every text waits for review †.

## Purpose

The captor decides who gets an address and for how long, and both sides read later what happened.

## Layout

- `h3` "Pedidos de endereço", under the `h2` "Catálogo" of the shared page. Radios side by side: "Recebidos" (default; with some waiting, "Recebidos, 2 esperando") and "Enviados" (`?ver=enviados`). "Situação" (`?situacao=`): "Esperando resposta" (default when there is one), "Liberados", "Encerrados", "Todos".
- Without `workspace:write`: "Só o titular ou um administrador da sua conta cuida dos pedidos de endereço." †, and no request is read.
- One card for each request, newest first, 20 for each page. Not a table: each has its actions.

### "Recebidos"

- "IM-0042 · {título}" as a link to the property; "Bruno Inventado · CRECI-GO 11111"; the reason: "Tem um cliente interessado" / "Quer marcar uma visita" / "Quer conhecer o imóvel antes de oferecer"; "Pediu em 27/12/2026, 14:05".
- "Conversar no WhatsApp" (new tab), while it is waiting or released.

| Situation | Text | Buttons |
|---|---|---|
| Waiting | `CircleAlert` "Esperando a sua resposta até 03/01/2027" | "Liberar endereço", "Não liberar" (`outline`) |
| Released | `CircleCheck` "Liberado até 26/01/2027" and "Abriu o endereço em 27/12/2026 e mais 2 dias" / "Ainda não abriu o endereço" | "Encerrar acesso" (`outline`) |
| Not released | "Você não liberou em 28/12/2026" | |
| Expired, also when it was closed later by a new request (cause `date`) | "Venceu sem resposta em 03/01/2027" | |
| Withdrawn | "Retirado por quem pediu" | |
| Ended by the captor or by its date | "Acesso encerrado em 10/01/2027" | |
| Ended by another authorization or a change of the owners | "Acesso encerrado em 10/01/2027: a autorização ou o proprietário mudou" | |
| Ended by a change of the address | "Acesso encerrado em 10/01/2027: o endereço do imóvel mudou" | |
| Ended because the captor took the broker out of "Quem vê" | "Acesso encerrado em 10/01/2027: você tirou este corretor de Quem vê" | |
| Ended because an account stopped taking part | "Acesso encerrado em 10/01/2027: uma das contas deixou de participar do catálogo" | |
| The account of who asked was erased | the name, the CRECI, the reason and the days stay. "A conta deste corretor foi apagada. O nome e o CRECI continuam neste pedido, como registro." Without WhatsApp **[confirmar com advogado]** | |
| Ended by a restore | "Acesso encerrado: o Imobflix voltou a uma cópia de segurança" | |
| Ended because the property left | "Acesso encerrado em 10/01/2027: o imóvel saiu do catálogo" | |
| Cancelled, the property left | "Cancelado em 10/01/2027: o imóvel saiu do catálogo" | |
| Cancelled by another authorization or a change of the owners | "Cancelado em 10/01/2027: a autorização ou o proprietário mudou" | |
| Cancelled by a change of the address | "Cancelado em 10/01/2027: o endereço do imóvel mudou" | |
| Cancelled because the captor took the broker out of "Quem vê" | "Cancelado em 10/01/2027: você tirou este corretor de Quem vê" | |
| Cancelled because an account stopped taking part | "Cancelado em 10/01/2027: uma das contas deixou de participar do catálogo" | |
| Cancelled by a restore | "Cancelado: o Imobflix voltou a uma cópia de segurança" | |

- **The cause is always the true one** (`end_cause`, criterion 29), in "Cancelado" and in "Acesso encerrado". "A autorização ou o proprietário mudou" is one text for both: never which of the two, nor a name. "Uma das contas" does not say which.
- The days of the openings open in a list. The one of the account who answered: "Respondido por {nome}", only when the account has more than one person.
- Property removed or erased: "IM-0042", without a link and without a title.

**"Liberar endereço",** `FormSheet`:

Three steps, one decision in each (`FormSteps`), under "IM-0042, para Bruno Inventado":

1. "O que Bruno Inventado vai ver" †: the address as it is now, only what is filled, in the lines that the other broker reads (one component draws both), and "WhatsApp para parceiros: (62) 99999-1111" †. Without a number or a street: "O endereço do seu imóvel está incompleto. Se você completar, este pedido é cancelado e o corretor precisa pedir de novo." † + "Completar" (new tab): a change of the address ends the request (criterion 29). It does not stop the release.
2. "Por quanto tempo?" radios "7 dias", "15 dias", "30 dias", none chosen: "Escolha por quanto tempo." And "O acesso também termina se a autorização, o proprietário ou o endereço mudar, se você tirar este corretor de Quem vê, ou se um de vocês deixar o catálogo."
3. "O proprietário concordou?" † Checkbox, not marked: "O proprietário concordou em mostrar o endereço a este corretor." **[confirmar]** Without it: "Confirme com o proprietário antes de liberar." And "Você pode encerrar o acesso quando quiser, mas quem já leu o endereço pode ter anotado." Button "Liberar". Toast "Endereço liberado."

The steps only open after the address and the WhatsApp were read, both again at each opening: what was in the memory opens nothing, and a reading that failed is a failure. When one of them changes with the sheet open: "O endereço ou o seu WhatsApp para parceiros mudou. Feche e confira de novo antes de liberar." † takes the place of the steps, with "Fechar". The address stays in the memory of the open sheet, and leaves with it.

- **"Não liberar",** `ConfirmDialog`: "Não liberar o endereço?", "Bruno Inventado vai ler só que não foi liberado, sem o motivo.", "Não liberar". Toast "Endereço não liberado." †
- **"Encerrar acesso",** `ConfirmDialog`: "Encerrar o acesso?", "O endereço para de abrir agora para Bruno Inventado.", "Encerrar acesso". Toast "Acesso encerrado." †

### "Enviados"

- "IM-0042, de Ana Exemplo · CRECI-GO 00000", link to the property of the catalogue; the own reason and the day.
- The states of "Endereço completo" in `catalogue-property.md`, with "Retirar pedido", "Falar com Ana Exemplo" and "Ver endereço", which leads there: the list never shows an address. Asking again is also done there, by the link of the title. Withdrawn: "Você retirou este pedido." †
- Cancelled by the system, whatever the reason: "Seu pedido foi cancelado em 10/01/2027." Never why: it may be about the owner. A request that expired keeps "Seu pedido venceu sem resposta.", also when a new one closed it. The other exception is the restore, which is ours: "O Imobflix voltou a uma cópia de segurança e encerrou os pedidos e os acessos.", as in the page of the property.
- An offer that this account does not see now, whatever the reason: "Este imóvel não está no catálogo para você agora.", without a link. Never why.

## States

| State | What appears |
|---|---|
| Loading | 3 cards in grey |
| Empty, "Recebidos" | "Nenhum pedido recebido", "Quando um corretor pedir o endereço de um imóvel seu, aparece aqui e no Início." |
| Empty, "Enviados" | "Nenhum pedido enviado", "Peça o endereço na página de um imóvel do catálogo.", "Ver o catálogo" |
| Empty by the situation | "Nenhum pedido nesta situação", "Ver todos" |
| Withdrawn, cancelled or answered meanwhile (409, 404) | "Este pedido mudou. Veja a situação de agora." and the list is read again. In the sheet it takes the place of the steps, with "Fechar" |
| Its date passed with the page open | the text of who expired or ended, without buttons, before the routine writes it |
| No answer | "Não deu para confirmar se o endereço foi liberado. Confira na lista antes de repetir." The same for the other actions, with their verb |

## Keyboard and screen readers

Each button has the code and the name: "Liberar endereço do IM-0042 para Bruno Inventado". After an answer, the focus goes to the next card waiting, or to the title. Who comes from a line of Início lands on the card of that request. **Known limit:** with more than 20 waiting, that card may be on page 2: the list opens on the first one, and the person turns the page.
