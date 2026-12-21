# App shell

## Purpose

Frame every signed-in page: navigation to the eight areas, the brand, and the main content region. In Phase 0 only Configurações has content; the other areas are placeholders.

## Navigation items

| Label | Route | lucide icon | Phase 0 |
|---|---|---|---|
| Início | `/` | `House` | placeholder |
| Clientes | `/clientes` | `Users` | placeholder |
| Negócios | `/negocios` | `KanbanSquare` | placeholder |
| Imóveis | `/imoveis` | `Building2` | placeholder |
| Afiliados | `/afiliados` | `Handshake` | placeholder |
| Publicações | `/publicacoes` | `Megaphone` | placeholder |
| Financeiro | `/financeiro` | `Wallet` | placeholder |
| Configurações | `/configuracoes` | `Settings` | list with one link: Auditoria |

The list lives in one array in `components/shared` and feeds both the sidebar and the mobile bar. Brand name comes from `lib/brand.ts`.

## Layout

**≥ lg (1024 px): sidebar.** Fixed left, 240 px, `bg-sidebar`, right border `sidebar-border`. Top: brand name (`text-base font-semibold`, links to `/`). Below: `<nav aria-label="Principal">` with a `<ul>` of links, each icon (20 px, `aria-hidden`) + label, `h-9 px-3 rounded-md text-sm`. Configurações sits at the bottom, separated by a border. Content to the right, `max-w-6xl`, padding per design system.

**< lg: top bar + bottom bar.**
- Top bar (56 px, sticky, `bg-background` with bottom border): brand name only.
- Bottom bar (64 px + `env(safe-area-inset-bottom)`, fixed, `bg-sidebar`, top border): `<nav aria-label="Principal">` with five equal items, icon above a `text-xs` label: **Início, Clientes, Negócios, Imóveis, Mais**.
- "Mais" opens a `Sheet` from the bottom with the remaining items (Afiliados, Publicações, Financeiro, Configurações) as full-width 48 px rows. Title "Mais opções" (`SheetTitle`). Choosing an item closes the sheet.
- Content gets `pb-20` so nothing hides under the bar.

**Why a bottom bar and not a hamburger sheet:** the broker uses the phone daily for leads, follow-ups and deals; those areas must be one thumb tap away and always visible. Four direct items plus "Mais" keeps labels readable at 360 px (72 px per item). A hamburger hides everything behind two taps.

## Active state

- Active item: link has `aria-current="page"`; matches when the path equals the route or starts with `route + "/"` (`/` matches only itself).
- Sidebar: `bg-sidebar-accent text-sidebar-accent-foreground font-semibold` plus a 3 px left bar in `sidebar-primary`. Shape and weight carry the state, not color alone.
- Bottom bar: icon and label in `text-primary`, label `font-semibold`, 3 px bar on top of the item. "Mais" is active when the current route is one of its items.
- Hover (desktop): `bg-sidebar-accent`.

## Keyboard and screen readers

- **Skip link** is the first focusable element: "Pular para o conteúdo", visually hidden until focused, then shown top-left over the bar (`bg-background`, focus outline). Targets `<main id="conteudo" tabindex="-1">`.
- Landmarks: `<header>` (top bar), `<nav aria-label="Principal">` (only one rendered per breakpoint, the other is `hidden`, not just visually hidden), `<main>`.
- Tab order: skip link → brand → nav items in list order → main. Links are native `<a>` (Next `Link`), activated with Enter.
- "Mais" is a `<button aria-haspopup="dialog" aria-expanded>`. The sheet traps focus, Esc closes it, focus returns to "Mais".
- After a route change, focus moves to the page `h1` (with `tabindex="-1"`) so screen readers announce the new page.
- Each page sets `<title>`: "{Página} · {brand}".

## Placeholder pages

Every placeholder route renders the page header (title = nav label) and the shared empty state:

- Icon: the nav icon.
- Title: "Disponível em breve"
- Text: "Esta área ainda está em construção. Ela aparecerá aqui assim que estiver pronta."
- No action button.

## Configurações (`/configuracoes`)

Page header "Configurações". A card list with one entry: link "Auditoria" (`ScrollText` icon), description "Histórico de alterações feitas na conta, por quem e por qual canal." The whole row is the link, 56 px tall, chevron on the right.

## States

The shell itself has no loading state (static). Route-level `loading.tsx` shows the page's skeleton inside `<main>`; the nav stays visible. `error.tsx` uses the shared error state with "Tentar novamente" calling `reset()`. `not-found.tsx`: title "Página não encontrada", text "O endereço pode estar errado ou a página foi removida.", button "Ir para o Início".
