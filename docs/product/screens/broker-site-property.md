# Site of the broker: property (`/corretor/{endereço}/imoveis/{título-e-código}`)

Uses `broker-site-shared.md` and the form of `broker-site-contact.md`. Criteria 8, 14 to 21, 43 and 56 of `../broker-site.md`. Texts wait for review †.

## Purpose

Show what the owner allowed, and make asking easy.

## Layout

Order at 360 px, one column:

1. "Imóveis" with `ArrowLeft`, back to the list.
2. **Photos.** The first one large, 4:3, and "Ver as {n} fotos". Beside it, up to 4 small ones from `md`.
3. `h1` with the title. "{bairro}, {cidade} · GO". "Código IM-0042".
4. **Price.** One block for each purpose that is open, sale first:
   - "À venda" and "R$ 650.000", large, in one line. "Aceita financiamento" and "Aceita permuta" when true; when not, nothing.
   - "Para alugar" and "R$ 2.500 por mês". "Disponível em 15/01/2027" or "Disponível já". "Garantia: caução, fiador ou seguro-fiança." with the ones filled, and "Você escolhe uma delas com {nome}." when there is more than one **[confirmar]**. Without any filled, nothing.

   Under both, once, only what exists: "Condomínio" "R$ 480 por mês", "IPTU" "R$ 1.900 por ano" (or "por mês"). No total is added up **[confirmar]**.
5. **Main numbers:** area, quartos, suítes, banheiros, vagas, each with icon and word.
6. `h2` "Sobre o imóvel": the text of the site, with line breaks. An address in it is not a link.
7. `h2` "Características": the other fields of the table of the spec, as `dl`: "Tipo", "Área total" when there is also a private one, "Salas", "Andares do imóvel", "Ano de construção", "Banheiro privativo", "Mobiliado". Only the filled ones.
8. `h2` "Localização": "{bairro}, {cidade} · GO" and "O endereço completo é informado por {nome} no atendimento." No map.
9. **Contact:** `h2` "Gostou deste imóvel?", the name and the CRECI, the form with "Sobre: IM-0042 · {título}", "Quero" with "Comprar" and "Alugar" when both are open, and "Conversar no WhatsApp".
10. `h2` "Outros imóveis no {bairro}", up to 3. Without any, the section does not exist.
11. "Publicado em 26/12/2026."

From `lg`: photos over the whole width; 4 and 9 in a column of 22 rem on the right, which follows the scroll while it fits in the height of the window.

**At 360 px,** a bar at the bottom with the price (with both, the two in one line each) and "Pedir contato", which leads to the form. It disappears while the form is on the screen, never covers the focus, and leaves with text at 200%.

## Photos

- "Ver as {n} fotos" opens a `Dialog` over the whole screen: one photo at a time, "Anterior", "Próxima", "Foto 3 de 12", the caption, "Fechar". Arrows and touch work; Esc closes, and the focus goes back to what opened it.
- `alt`: the caption; without one, "Foto 3 de 12 de {título}".
- Without JavaScript: all the photos one below the other, and "Ver as {n} fotos" leads to them.

## States

| State | What appears |
|---|---|
| "Reservado" | the badge over the price, "Este imóvel está reservado. Peça contato se quiser saber se ele voltar a ficar disponível." and the button "Quero saber se voltar", with the same form |
| One photo | without small ones and without "Ver as fotos"; touching it opens it large |
| Only one purpose is open | nothing says that there was another one |
| The property left while the page was open | the form is accepted (criterion 43). The next page says that it is not in the site |
| Words of the address are old | 301 to the current one |
| It is not public now | 404 of `broker-site-shared.md` |

**Never on this page, nor in its code:** street, number, CEP, building, floor, unit, name of the condominium, landmarks, owner, tenant, rental contract, authorization, commission, how long it is for sale, how many people asked.

## Keyboard and screen readers

Order of focus is the visual one of 360 px. The dialog has the name "Fotos de {título}" and says the number of the photo politely when it changes. The price is one text: "Preço de venda: R$ 650.000", "Aluguel: R$ 2.500 por mês".
