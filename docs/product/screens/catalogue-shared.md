# Catalogue: what every page shares (`/imoveis/catalogo`)

**To be built switched off.** Source: `../catalogue.md`. Uses `phase-2-shared.md` (sheets, 409, lost answers, common states), `access-shared.md` and `properties.md` of this folder: **what is not said here is as there.** Every text is new and waits for review †; **[confirmar]** as in the spec. Examples use invented people.

## Vocabulary

| Concept | Say | Never |
|---|---|---|
| Catalogue | "Catálogo" | "marketplace", "portal", "vitrine" |
| Who captured | "quem captou", or the professional name | "dono", "captador" alone, "anunciante" |
| Other brokers | "outros corretores" | "concorrentes" |
| To offer | "pôr no catálogo", "tirar do catálogo" | "publicar", which is the site |
| Address | "endereço completo" | "localização exata" |
| Release | "endereço liberado", "não liberado" | "aprovado", "negado" |
| Owner of the property | "proprietário", only for the captor | for the others, nothing about them |

## Who and where

- `catalogue_enabled` in `GET /api/me` and `property:read`, in an individual account. Otherwise: no link, no request, and the address is a page not found.
- **Under the `h1` "Imóveis",** one more link after "Aluguéis do mês": "Catálogo" (`PropertyAreas`). The menu does not change.
- Inside, `h2` "Catálogo" with links: "Encontrar" (`/imoveis/catalogo`), "Meus no catálogo" (`/meus`) and "Pedidos de endereço" (`/pedidos`). `aria-current="page"`. With something waiting: "Pedidos de endereço (2)". At 360 px they wrap in two lines, each 44 px high.
- Tab titles: "Catálogo · {brand}", "Imóvel do catálogo · {brand}", "Meus no catálogo · {brand}", "Pedidos de endereço · {brand}". Never a title, a district nor a name.
- The assistant sees "Encontrar" and "Meus no catálogo" to read, without the buttons.

## First time

In place of every page of the catalogue, for who has `workspace:write`:

- `h2` "Entre no catálogo", "Encontre imóveis de outros corretores e ofereça os seus. Nada seu aparece até você escolher."
- "WhatsApp para parceiros" (`InternationalPhoneField`): "Um corretor só vê este número quando você pede ou libera um endereço." It starts empty.
- `h3` "Regras do catálogo" **[confirmar]**:
  1. "Não anuncie um imóvel de outro corretor sem combinar com quem captou."
  2. "Não copie o catálogo nem passe os dados a quem não participa."
  3. "Use o endereço liberado só para o motivo do pedido e não repasse."
  4. "Fale com o proprietário só por meio de quem captou."
  5. "Ofereça só imóveis com autorização assinada que permita outros corretores."
- Checkbox, not marked: "Li e aceito as regras do catálogo." Without it: "Marque para continuar."
- Button "Entrar no catálogo". Then "Encontrar", with the focus on its title.

Without `workspace:write`: "O titular ou um administrador precisa entrar no catálogo primeiro." New rules: the same block, `h2` "As regras do catálogo mudaram", with the number kept.

**Something of the profile is missing:** `TriangleAlert`, "O catálogo está fechado para você agora.", the reason and the way: "O CRECI do seu perfil não está ativo." + "Conferir CRECI"; "O CRECI do seu perfil não é o que conferimos." + "Falar com o suporte"; "O CRECI do seu perfil não passou na nossa conferência." † + "Ver no perfil" †, to the step CRECI of Perfil (`creci_check`); "Falta a foto no seu perfil." + "Ir para o perfil". Under it, only when there is something offered: "Seus imóveis também saíram do catálogo, e voltam quando isso for resolvido. Os endereços liberados não abrem agora, e podem precisar de novo pedido." †: inside the 5 minutes of criterion 29 they open again by themselves.

**Blocked by our team:** the same place, "O catálogo está fechado para você. Fale com o suporte." + "Falar com o suporte". No other reason. The rest of the product goes on.

## Formats

- Price: "R$ 650.000" in cards when the cents are zero, "R$ 650.000,00" in the page. Areas and counts as in the list of properties.
- Broker: "Ana Exemplo · CRECI-GO 00000" **[confirmar]**, always the two together, wrapping and never cut.
- "Reservado": `StatusBadge`, `Clock` and word, muted.
- Day: "27/12/2026".

## States

| State | What appears |
|---|---|
| Not found: closed, out, not for this account, or never existed | "Este imóvel não está no catálogo.", "Ele pode ter saído ou não estar disponível para você.", "Ver o catálogo". Always the same text |
| 429 by minute | the shared text |
| 429 by day, list or property | "Você chegou ao limite de consultas de hoje. O catálogo volta amanhã." The own properties and requests go on |
| 429 in 30 days | "Você chegou ao limite de imóveis vistos nos últimos 30 dias. O catálogo volta em {data}." For the ones opened: "… de imóveis abertos nos últimos 30 dias. Volta a abrir em {data}." |
| The wait of any limit has passed, also in a tab left open overnight | "O limite já passou." † + "Tentar novamente" |
| The switch went off with the page open | page not found at the next request |

What was read of the catalogue leaves the memory with the access, as the other data of Imóveis, and no search of it is kept between accounts.

## Início

One block, "Catálogo", for who has `workspace:write`, only with something new, up to 5 lines, oldest first. Loading and failing show nothing.

| Line | Leads to |
|---|---|
| "{Bruno Inventado} pediu o endereço do imóvel IM-0042." | the request, in "Recebidos" |
| "Endereço liberado: imóvel IM-0042, de {Ana Exemplo}." | the request, in "Enviados" |
| "5 imóveis seus esperam a sua confirmação para voltar ao catálogo." Always the first line, until none waits | "Meus no catálogo" |

An address not released is not a line: it is read in the list. A line leaves when the person opens what it leads to. There is no e-mail.
