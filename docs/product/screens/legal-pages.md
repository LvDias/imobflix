# Legal pages (`/termos`, `/privacidade`)

Uses `access-shared.md`. Criterion 1.

## Purpose

Let anyone read what they accept at sign-up, signed in or not.

## Content

- `h1`: "Termos de uso" / "Política de privacidade".
- Under it: "Versão {versão}, de {data}." It is the same version stored with the acceptance.
- Body: sections with `h2`, plain text, no accordion.
- **Placeholder** until Luan sends the final text, before the first deploy: "Texto provisório. A versão final será publicada antes da abertura do Imobflix." The brand comes from `lib/brand.ts`.
- At the end, a link to the other page and "Dúvidas? Fale com o suporte."

## Layout

Brand at the top, one column, `px-4 py-6`, text up to `max-w-prose`, at every width. No card and no app navigation.

## States

Static pages: no loading, empty or error state of their own. They never redirect, even without a session.

## Keyboard and screen readers

One `h1`, `h2` in order. Links are underlined, not marked by color alone. They open from the sign-up in a new tab, so there is no "Voltar" button.
