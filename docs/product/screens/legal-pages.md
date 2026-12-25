# Legal pages (`/termos`, `/privacidade`)

Uses `access-shared.md`. Criterion 1.

## Purpose

Let anyone read what they accept at sign-up, signed in or not.

## Content

- `h1`: "Termos de uso" / "Política de privacidade".
- Under it: "Versão {versão}, de {data}." It is the version in force, by `GET /api/terms`, the same stored with the acceptance.
- Body: sections with `h2`, paragraphs and lists, no accordion.
- A version that is not in force yet: above the text, "A versão {versão} vale a partir de {data}." † and "Ler a versão {versão}" †.
- Below the text, "Versões anteriores" †, with a link to each one. With a single version, neither shows.
- **Placeholder** until Luan sends the final text, before the first deploy: "Texto provisório. A versão final será publicada antes da abertura do Imobflix." The brand comes from `lib/brand.ts`.
- At the end, a link to the other page and "Dúvidas? Escreva para {suporte}." †

## Each version

`/termos/{versão}` and `/privacidade/{versão}`: the text of that version, "Ver a versão em vigor" †, and the other text of the same version. A number that does not exist is a page not found. A published text never changes: another one is another version, and a test keeps the hash of each one published. The provisional text is 0.1 for good: the final one is another version.

## Layout

Brand at the top, one column, `px-4 py-6`, text up to `max-w-prose`, centered, at every width. No card and no app navigation.

## States

With a single version, and in the page of each one, there is no loading or error state. With more, `/termos` and `/privacidade` wait for the version in force. When it cannot be read, or the page does not have it: "Não foi possível saber qual versão vale hoje." †, "Tente de novo ou leia uma das versões abaixo." †, "Tentar novamente" and the links of all of them. The page never guesses which one is in force. They never redirect, even without a session.

## Keyboard and screen readers

One `h1`, `h2` in order. Links are underlined, not marked by color alone. They open from the sign-up in a new tab, so there is no "Voltar" button.
