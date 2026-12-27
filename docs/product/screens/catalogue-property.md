# Catalogue: one property (`/imoveis/catalogo/{id}`)

**To be built switched off.** Uses `catalogue-shared.md`. Criteria 7 to 9, 19, 23 to 29 and 31 of `../catalogue.md`. Every text waits for review †.

## Purpose

Decide whether it fits the customer, and ask for the address when there is a reason.

## Layout

One column; from `lg`, photos and text on the left and the blocks "Quem captou" and "Endereço completo" on the right.

1. "← Catálogo", back to the list as it was. `h1` title; "Código IM-0042" with `CopyButton`; "Reservado" when it is so; "{categoria} · {bairro}, {cidade} (GO)".
2. **Photos** with the captions of the copy, as a list; each opens larger, with "Anterior" and "Próxima".
3. **Price,** `text-xl`, "Aceita financiamento", "Aceita permuta", "Condomínio R$ 480,00 por mês · IPTU R$ 1.200,00 por ano". Only what is filled.
4. **Características** and **Descrição,** as in the record, only what is filled, without "Não informado".
5. **"Quem captou":** "Ana Exemplo", "CRECI-GO 00000", "Atende em Goiânia e Trindade." Without a phone.
6. **"Endereço completo",** below.
7. At the end, small: "No catálogo desde 20/12/2026." · "Antes de oferecer a um cliente, combine com Ana Exemplo." · "Avisar sobre um problema" (e-mail to the support, with the code and the name of who captured).

## "Endereço completo"

| State | What appears |
|---|---|
| Nothing asked | "Você vê só o bairro. Peça o endereço a Ana Exemplo quando precisar." + "Pedir endereço" |
| Reservado | "Imóvel reservado: não recebe pedidos agora." |
| Asked | `Clock` "Pedido enviado em 27/12/2026. Vale até 03/01/2027." + "Retirar pedido" |
| Released | `CircleCheck` "Endereço liberado para você até 26/01/2027." + "Ver endereço", and "Falar com Ana Exemplo" (WhatsApp, new tab) |
| Not released | "Não liberado em 28/12/2026. Você pode pedir de novo a partir de 04/01/2027." |
| Expired without an answer, also when a new request closed it | "Seu pedido venceu sem resposta." + "Pedir de novo" |
| Cancelled by the system | "Seu pedido foi cancelado em 10/01/2027." + "Pedir de novo". Never why |
| Ended, whatever the reason | "Seu acesso ao endereço terminou em 26/01/2027." + "Pedir de novo". Never why |
| Cancelled or ended by a restore | "O Imobflix voltou a uma cópia de segurança e encerrou os pedidos e os acessos." + "Pedir de novo" |
| Without `workspace:write` | "Só o titular ou um administrador da sua conta pede o endereço." |

- **"Pedir endereço",** `FormSheet`: "Ana Exemplo vai ver o seu nome, o seu CRECI, o seu WhatsApp para parceiros, (62) 99999-0000, e o motivo." Then "Por que você precisa?" with the radios "Tenho um cliente interessado", "Quero marcar uma visita", "Quero conhecer o imóvel antes de oferecer", none chosen ("Escolha um motivo."), and "Não mande dados do cliente: combine a visita direto com quem captou." Button "Enviar pedido". Toast "Pedido enviado."
- **"Ver endereço"** opens in the place: street, number, complement, block, unit, floor, condominium, district, city, CEP, only what is filled, in one `address`, with "Copiar endereço". Under it "Não repasse. Quem captou vê o dia em que você abriu." It closes after 5 minutes, also when the phone slept meanwhile, and at once when the page is left, also one that the browser keeps for "Voltar": "O endereço foi escondido. Abra de novo se precisar." When the account changes in another tab, the copy of the page that is left has no address, here and in "Liberar endereço".
- **"Retirar pedido":** without a question; toast "Pedido retirado."

| Refusal | Text |
|---|---|
| 10 in the day | "Você já fez 10 pedidos hoje. Tente amanhã." |
| 5 waiting for the same broker | "Ana Exemplo ainda tem 5 pedidos seus para responder." |
| It left the catalogue meanwhile | the page of not found |
| No answer | "Não deu para confirmar se o pedido foi enviado. Toque de novo em Enviar pedido, sem mudar nada: ele não vai duas vezes." |

## The own property

The same page, with a fixed bar above: "É assim que outros corretores veem o seu imóvel." + "Editar". "Endereço completo" says "Outros corretores precisam pedir o endereço a você." Out of the catalogue, it opens the same, with "Fora do catálogo agora: {motivo}."

## Keyboard and screen readers

After "Enviar pedido" and "Retirar pedido", the focus goes to the title "Endereço completo", and the new state is read politely. The address, when it opens, takes the focus. Hiding it is announced and does not move the focus unless it was inside.
