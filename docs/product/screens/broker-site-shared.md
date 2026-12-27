# Site of the broker: what every public page shares

Source: `../broker-site.md`. Uses the forms and states of `access-shared.md` only where it says so. **The site is not the app:** no menu of it, no session, no notice of it. Every text is new and waits for review †; **[confirmar]** as in the spec. Examples use invented people.

## Vocabulary

| Concept | Say | Never |
|---|---|---|
| Property | "imóvel" | "anúncio", "produto" |
| Request | "pedir contato", "falar com {nome}" | "lead", "cadastro" |
| Sale and rent | "comprar", "alugar" for what the visitor wants; "à venda", "para alugar" for the property | "locação", "venda e locação" |
| Neighbourhood | "bairro" | "localização exata" |
| Owner of the property | nothing: it is not mentioned | "proprietário" |

{nome} is always the professional name of the profile.

## Frame

**Header,** in one line when it fits: the round photo (48 px) and, beside it, the name and under it "Corretor(a) de imóveis · CRECI-GO 00000" **[confirmar]**, all one link to the home. On the right "Imóveis", "Sobre", "Contato", with `aria-current="page"`, or `true` in the page of a property. Not fixed on the top.

- **360 px:** the three links go to a second line, each at least 44 px high. No hidden menu.
- The CRECI wraps, and is never cut nor smaller than `text-sm`. Without the photo loaded: the initials, hidden from screen readers.

**Footer,** in every page:

- "{nome}", "Corretor(a) de imóveis", "CRECI-GO 00000".
- "As informações podem mudar sem aviso. Confirme preço e disponibilidade com {nome}." † **[confirmar]**
- Links: "Como o Imobflix trata os dados" (`/privacidade`), "Política de privacidade de {nome}" when there is one, "Avisar sobre um problema" (e-mail of the support, with the address of the page in the text).
- "Site feito com {brand}" †, in text.

## Look

- **Federo** in the titles, the name of the broker and the amounts; Geist in the rest. Corners of 2 px. The arrangement of the home is the one of the template in use (`site-templates.md`); the list, a property and "Sobre" are the same in all.
- The tokens of the light theme, always, also with the phone in dark mode (`color-scheme: light`).
- **Accent** (`--site-accent`) only in: main button (text `--label-foreground`), links, marked filter, line under the page of now. Never as background of a page nor of a text of another colour.

| "Cor do site" | Token |
|---|---|
| "Preto" (default) | `--primary` |
| "Cinza", "Vermelho", "Laranja", "Mostarda", "Verde", "Azul", "Roxo", "Rosa" | the label colour of the same name |

Each has at least 4.5:1 with the text on it and with white, by the table of `design-system.md`. The focus ring is `--ring` in all of them.

- Width up to 75 rem, `px-4`, `md:px-6`. Text up to `max-w-prose`.

## Card of a property

One link, whole: photo 4:3 with the space kept, "Reservado" on it when it is so, then price, title (2 lines, whole in the template that lists them), "{bairro}, {cidade}", "120 m² · 3 quartos · 2 vagas", "Código IM-0042".

- **Price in the card:** of the purpose of that list. Out of a list, in the home and in the similar ones: "Venda: R$ 650.000" and "Aluguel: R$ 2.500 por mês", in two lines, only what is open.
- A property for both, in a list, has under the price "Também para alugar" or "Também à venda", without the other amount: two prices together confuse.
- Name for screen readers: what is written in it, in that order. The photo has empty `alt`: the title already says it.
- What is missing is left out, never "Não informado".
- One column at 360 px, two from `sm`, three from `lg`.
- "Reservado": `Clock` and word, in the warning colour.

## Formats

- Price: "R$ 650.000", with the cents only when there are any, in the cards and in the page of the property. Rent always with "por mês", never "/mês" alone.
- Day it is free: "Disponível em 15/01/2027"; one that passed, "Disponível já"; not filled, nothing.
- Area: "120 m²", "3,5 hectares". Counts as in the app: "1 quarto", "2 vagas".

## States

| State | What appears |
|---|---|
| Loading | nothing of its own: the page comes ready from the server. Photos have a `bg-muted` space |
| **404,** anything that is not public now, status 404 | `h1` "Esta página não está disponível." "O endereço pode ter mudado ou o site pode estar desligado." No name, no CRECI, no link to a broker |
| **404 of a property** in a site that is on, status 404 | the frame of the site, `h1` "Este imóvel não está neste site.", "Ele pode ter sido vendido, alugado ou retirado. Veja outros imóveis de {nome}.", button "Ver imóveis" and up to 3 cards |
| **429** | "Muitos acessos em pouco tempo. Espere um minuto e atualize a página." |
| **503,** API down | "O site está fora do ar por alguns minutos. Tente de novo daqui a pouco." with `Retry-After` |
| Photo that does not load | the icon `ImageOff` in the same space, "Foto indisponível" |
| Without network, in a page already open | only the form speaks of it (`broker-site-contact.md`) |

## Keyboard and screen readers

- First link: "Pular para o conteúdo". Marks: `header`, `nav` ("Páginas do site"), `main`, `footer`. One `h1`.
- Links to WhatsApp, policy and e-mail: "(abre em nova aba)" in the accessible name, `rel="noopener noreferrer"`.
- Nothing moves alone. Targets of 44 px. 320 px with text at 200% without sideways scrolling.
