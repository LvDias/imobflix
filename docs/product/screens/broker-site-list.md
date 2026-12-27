# Site of the broker: list (`/corretor/{endereço}/imoveis`)

Uses `broker-site-shared.md`. Criteria 7, 52 and 54 of `../broker-site.md`. Texts wait for review †.

## Purpose

Find what fits, with an address that can be sent to somebody.

## Layout

- **"Comprar" and "Alugar",** first, when the site has both: two links in a `nav` "Comprar ou alugar", the one of now with `aria-current="page"`. Changing keeps "Tipo", "Cidade", "Bairro", "Quartos" and "Vagas", and takes off price and order, because the amounts are others.
- `h1` "Imóveis à venda" or "Imóveis para alugar". Under it "{n} imóveis", or "1 imóvel".
- **Filters:** "Tipo", "Cidade" (only from two cities on), "Bairro", "Preço de", "Preço até", "Quartos", "Vagas", "Ordenar". Options only with what the site has, with the count beside: "Setor Exemplo (3)". The count is of the whole purpose, not of the other filters.
- In "Alugar" the price fields are "Aluguel de" and "Aluguel até", with "Aluguel por mês, sem condomínio e IPTU" beside them.
- "Quartos" and "Vagas": "Qualquer", "1 ou mais", "2 ou mais", "3 ou mais", "4 ou mais".
- "Ordenar": "Mais recentes", "Menor preço", "Maior preço"; with one "Tipo" chosen, also "Maior área".
- **360 px:** "Filtrar" (`SlidersHorizontal`) opens a native `details` over the list; closed, it says "Filtrar (2)" with two in use. From `lg`, all on sight, in lines above the cards.
- It is a `GET` form: "Ver imóveis" applies. Nothing changes the page while the person chooses. "Limpar filtros" is a link, beside what is in use.
- What is in use, above the cards, each with a link that takes it off: "Bairro: Setor Exemplo", name "Tirar o filtro Bairro: Setor Exemplo".
- Cards, 12 per page. Below, `nav` "Páginas": "Anterior", "Página 2 de 5", "Próxima", all links.

## States

| State | What appears |
|---|---|
| Nothing with the filters | "Nenhum imóvel com estes filtros.", "Diga o que você procura e {nome} fala com você.", "Limpar filtros" and "Pedir contato" |
| No property in the site | the text of the home |
| "Alugar" in the address, and the site has nothing to rent now (or the other way) | "Nenhum imóvel para alugar agora.", "Ver imóveis à venda" when there are, "Diga o que você procura e {nome} fala com você." and "Pedir contato". Status 200, `noindex` |
| Only one property | without filters nor order |
| "Preço de" above "até" | both go to the page, with "O preço inicial é maior que o final. Troque os valores." and no card |
| Something that is not a price | the field shows "Informe um valor em reais, como 350.000." and the other filters count |
| A filter that does not exist | ignored |
| Page above the last one, status 404 | "Esta página da lista não existe mais.", "Ver a primeira página" |
| Others | `broker-site-shared.md` |

## Keyboard and screen readers

- After applying, it is a new page: the focus starts at the top, and `<title>` has the count: "3 imóveis à venda · {nome}", "3 imóveis para alugar · {nome}". Without a filter: "Imóveis à venda em {cidade} · {nome}".
- The cards are a `ul`. The page of now has `aria-current="page"`.
- A field with a problem has `aria-invalid` and the text in `aria-describedby`.
