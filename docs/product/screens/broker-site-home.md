# Site of the broker: home (`/corretor/{endereço}`)

Uses `broker-site-shared.md`. Criteria 6, 12 and 53 of `../broker-site.md`. Texts wait for review †.

## Purpose

Say who the broker is and lead to a property or to a conversation in one touch.

## Layout

The template in use decides which parts appear, their order and the size of the opening and of the highlights (`site-templates.md`). The order below is the one of "Vitrine", the default, but for "Sobre", which it does not have. The opening is always the first.

1. **Opening,** large or small, with or without a picture: the photo of the broker, or one of a property with its title and the link to it. `h1` with the name, "Corretor(a) de imóveis · CRECI-GO 00000" **[confirmar]**, the opening phrase. Without a phrase, nothing in its place. The text comes first in the large one, and the picture in the small one. Buttons: "Ver imóveis" (main) and "Falar com {nome}" (`outline`).
2. **Search,** `h2` "Encontre um imóvel". A `GET` form to the list: "O que você procura?" with the radios "Comprar" and "Alugar", only when the site has both and with "Comprar" chosen; "Tipo", "Bairro", "Preço até", "Buscar". Choosing "Alugar" changes the label to "Aluguel até, por mês", also without JavaScript. Only with 4 properties or more.
3. **Highlights,** `h2` "Imóveis em destaque" when the broker chose them, and "Imóveis" with the last published. Up to 6 cards, or 3: all equal, the first one large, or in a list. For sale and for rent together, each with its price written out (`broker-site-shared.md`). Below, only when there are more than the ones shown: "Ver {n} imóveis à venda" and "Ver {n} imóveis para alugar", the ones that exist.
4. **Area,** `h2` "Onde {nome} atende": cities, and up to 12 neighbourhoods of the profile as text. Without them, the section does not exist.
5. **About,** `h2` "Sobre {nome}": the first lines of the presentation and "Mais sobre {nome}". Without a presentation, the section does not exist.
6. **Contact,** `h2` "Fale com {nome}", "Conte o que você procura.", button "Pedir contato", which opens Contato, and "Conversar no WhatsApp" when there is a number.

At 360 px everything is one column. From `lg`, the picture of a large opening stays on the right.

## States

| State | What appears |
|---|---|
| No property now | in place of 3, and without 2: "Novos imóveis em breve.", "Diga o que você procura e {nome} fala com você.", "Pedir contato". "Ver imóveis" leaves the opening |
| Form off, with WhatsApp | "Pedir contato" becomes "Conversar no WhatsApp" |
| Others | `broker-site-shared.md` |

## Keyboard and screen readers

The search is a `form` with `role="search"` and the name "Buscar imóveis". The order of focus is the one of the page.
