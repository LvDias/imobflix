# Site of the broker: about (`/corretor/{endereço}/sobre`)

Uses `broker-site-shared.md`. Criteria 9 and 16 of `../broker-site.md`. Texts wait for review †.

## Purpose

Show who attends, with the registration number in sight.

## Layout

One column; from `lg`, the photo on the left of 2 to 5. Without a photo, one column.

1. Photo, large, `alt` "Foto de {nome}".
2. `h1` "Sobre {nome}". "Corretor(a) de imóveis · CRECI-GO 00000" **[confirmar]**.
3. "Consultar o CRECI no conselho" is not built: it waits for a page of the council that opens without a login **[confirmar]**. Until then, nothing: we never say "verificado", because we did not verify with the council.
4. The presentation, with line breaks. Without one: "{nome} atende em {cidades}."
5. "Falar com {nome}" and, with a property, "Ver imóveis".
6. `h2` "Onde atende": cities and neighbourhoods, as a list.
7. `h2` "Especialidades" and `h2` "Idiomas", only when filled.

**Not here:** experience, agency, position, address, phones, e-mail, website and social networks of the profile, which are private; the kind and the situation of the CRECI; number of sales; reviews.

## States

Of `broker-site-shared.md`. There is no empty page: name, CRECI, photo and cities are required for the site to be on.

## Keyboard and screen readers

One `h1`, `h2` in order. Lists are `ul`.
