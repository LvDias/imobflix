# Catalogue: find a property (`/imoveis/catalogo`)

**To be built switched off.** Uses `catalogue-shared.md`. Criteria 6 to 9, 11, 22 and 31 of `../catalogue.md`. Every text waits for review †.

## Purpose

Find, while talking to a customer, a property of another broker that fits.

## Layout

- `h2` "Catálogo", "Imóveis à venda que outros corretores oferecem."
- **Filters:** "Cidade" always in sight. From `lg`, also "Tipo", "Preço de", "até" and "Quartos"; the others in "Filtros", as in the list of properties. "Ordenar" on the right.

| Label | Options |
|---|---|
| "Cidade" | select, "Goiânia (GO)". Only cities with something. Never "Todas" |
| "Tipo" | "Todos" and the ones of the city |
| "Bairro" | "Todos" and the ones of the city |
| "Preço de", "até" | `MoneyField` |
| "Quartos", "Vagas" | "Qualquer", "1 ou mais" to "4 ou mais" |
| "Ordenar" | "Mais recentes", "Menor preço", "Maior preço", "Maior área" (off without a "Tipo": "Escolha um tipo para ordenar por área.") |

- A price is asked for when the two fields are left, or with Enter: going from "Preço de" to "até" asks nothing, because each list counts in the day. Another page of the site does not lose the list either.
- Changing the city clears type and district. After a change, polite: "34 imóveis encontrados." or "Mais de 120 imóveis encontrados."
- **Card,** one link, one column at 360 px, two from `md`, three from `xl`: cover 4:3 with the space kept and "Reservado" on it, price, title (2 lines), "{bairro}, {cidade}", "120 m² · 3 quartos · 2 vagas", "De Ana Exemplo · CRECI-GO 00000".
- Name for screen readers: what the card shows, in the same order. The photo has empty `alt`.
- Shared pagination, 12 for each page. In the last one, with more than 120: "Mostramos até 120 imóveis por busca. Use os filtros para chegar aos outros."

## States

| State | What appears |
|---|---|
| Loading | 6 cards in grey |
| Nothing in the whole catalogue | icon `Building2`, "O catálogo ainda está vazio", "Seja o primeiro a oferecer um imóvel a outros corretores.", "Pôr um imóvel" (with `workspace:write`) |
| The city of the address has nothing any more | "Nada em {cidade} agora." and the select |
| Filters | "Nada encontrado com estes filtros", "Limpar filtros", which keeps the city |
| Error | "Não foi possível carregar o catálogo." + "Tentar novamente" |
| Limit | `catalogue-shared.md` |

**Not here:** search by text, by broker or by code; map; "Exportar"; who looked; how many brokers have it.

## Keyboard and screen readers

After a page or a filter, the focus stays on what was used; the new page puts it on the title of the list. The state of the search is only in the address, and the address never has a name.
