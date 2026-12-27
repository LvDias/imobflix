# App shell

## Purpose

Frame every signed-in page: navigation to the nine areas, the brand, and the main content region. In Phase 0 only Configurações has content; the other areas are placeholders.

## Navigation items

| Label | Route | lucide icon | Phase 0 |
|---|---|---|---|
| Início | `/` | `House` | placeholder |
| Painel | `/painel` | `LayoutDashboard` | `dashboards.md` |
| Clientes | `/clientes` | `Users` | placeholder |
| Negócios | `/negocios` | `KanbanSquare` | placeholder |
| Agenda | `/agenda` | `CalendarDays` | came in Phase 2 |
| Imóveis | `/imoveis` | `Building2` | placeholder |
| Afiliados | `/afiliados` | `Handshake` | placeholder |
| Publicações | `/publicacoes` | `Megaphone` | placeholder |
| Financeiro | `/financeiro` | `Wallet` | placeholder |
| Configurações | `/configuracoes` | `Settings` | list, below |

The list lives in one array in `components/shared` and feeds both the sidebar and the mobile bar. Brand name comes from `lib/brand.ts`.

## Layout

**≥ lg (1024 px): sidebar.** Fixed left, 240 px, `bg-sidebar`, right border `sidebar-border`. Top: brand name (`text-base font-semibold`, links to `/`). Below: `<nav aria-label="Principal">` with a `<ul>` of links, each icon (20 px, `aria-hidden`) + label, `h-9 px-3 rounded-md text-sm`. Configurações sits at the bottom, separated by a border. Content to the right, `max-w-6xl`, padding per design system.

**< lg: top bar + bottom bar.**
- Top bar (56 px, sticky, `bg-background` with bottom border): brand name and, on the right, the active account.
- Bottom bar (64 px + `env(safe-area-inset-bottom)`, fixed, `bg-sidebar`, top border): `<nav aria-label="Principal">` with five equal items, icon above a `text-xs` label: **Início, Clientes, Negócios, Financeiro, Mais**. A placeholder never takes a direct place: Imóveis takes the fourth one, and Financeiro goes to "Mais", when Imóveis is turned on. If the role cannot open one of the four, the next item of the menu that it opens, and that is ready, takes the place. In this bar a counter sits on the corner of the icon and the label is only the name; the accessible name still says it: "Financeiro, 12 para ver".
- "Mais" opens a `Sheet` from the bottom with the remaining items (Painel, Agenda, Imóveis, Afiliados, Publicações, Configurações) as full-width 48 px rows. Title "Mais opções" (`SheetTitle`). Choosing an item closes the sheet.
- Content gets `pb-20` so nothing hides under the bar.

**Why a bottom bar and not a hamburger sheet:** the broker uses the phone daily for leads, follow-ups and deals; those areas must be one thumb tap away and always visible. Four direct items plus "Mais" keeps labels readable at 360 px (72 px per item). A hamburger hides everything behind two taps.

## Active account

- The name of the active account, and its kind ("Conta individual" or "Imobiliária") in small text under it, are always shown: under the brand in the sidebar, on the right of the top bar below lg. With one account and none to create it is plain text (sr-only "Conta ativa: "); with one and something to create, the button ends in "Ver suas contas" and the sheet is "Suas contas", without the text about switching. With more than one it is a button, "Conta ativa: {nome}, {tipo}. Trocar de conta", with `ChevronsUpDown`: up to 2 lines in the sidebar, one line with an ellipsis and 44 px in the top bar. In the lists of accounts and in the question of a link, the kind and the role ("Imobiliária · Corretor") tell accounts with the same name apart, unless those are the same too.
- **List:** `Sheet` from the left at lg, from the bottom below it. Title "Trocar de conta", text "A troca vale para todas as abas abertas neste navegador. Nas outras, copie o que não foi salvo antes de recarregar." Rows of at least 48 px with the whole name; the current one has `Check`, "Conta atual" and `aria-current`, and only closes the sheet. "Trocando…" on the chosen row. Failure: alert on top, focused, "Não foi possível trocar de conta. Tente de novo."; after a lost answer, "Não deu para confirmar se a conta foi trocada. Tente de novo." † ("Verifique sua conexão e tente…" without any answer); on 404, "Não foi possível abrir esta conta."
- **New accounts:** after the list and a border, with `Plus`: "Criar imobiliária", while the server says `agency_creation_enabled`, and "Criar conta individual", for who owns none. They open `/criar-conta?tipo=imobiliaria` or `individual` (`workspace-creation.md`). Not in "Choosing". With unsaved text: "Ao sair desta página, o que não foi salvo se perde.", "Descartar e sair".
- **Unsaved text in the page:** before switching, "Descartar o que você digitou?", "Ao trocar para {conta}, o que não foi salvo se perde.", "Descartar e trocar".
- After switching, the document is loaded again at Início.
- **Choosing** (accounts, but none active): no menu, only the brand on top. "Escolha uma conta", "Escolha qual conta você quer abrir agora.", the rows in a `Card` with `divide-y` and `ChevronRight`, the link "Segurança do seu acesso" (`security-activity.md`) and "Sair". Also with a single account: the system never chooses. When this tab knows which account was lost: "Escolha outra conta", "Você não tem mais acesso à conta {nome}."
- **Suspended account** (`is_suspended` of the active one in `GET /me`; `docs/conventions/auth-base.md`): one page takes the place of all of its pages, at the same address, with no menu, no chat and no counter, only the brand on top. Nothing is asked of the account. "Conta suspensa" †, the name of the account, the sentence of the API, "Esta conta está suspensa. Fale com o suporte.", whose "suporte" is the link of always, and:
  - "Abrir outra conta" †, with the rows of "Escolha uma conta", only when there is another one that is not suspended;
  - "Segurança do seu acesso", which stays open and holds "Baixar meus dados", and "Sair". Between the two, "Criar conta individual", for who only takes part in the suspended account and owns no individual one. The owner of a suspended account is offered no new one, here or in the switcher: the API refuses it.
  - It says no reason and no day, and promises nothing about the data.
  - In the lists of accounts, a suspended one ends in "Suspensa" †. It can be chosen, and opens this page.
  - **With a page open:** a 403 `account_suspended`, or `GET /me` read again when the person comes back to the tab, loads the document again at the same address, less the `novo` that opens an empty sheet, so nothing of the account stays in memory nor in the pages left behind. What was typed is lost, and the new page says "O que você digitou não foi salvo." Limit: a request that was being sent at that moment may have been saved, although the notice says that it was not. It shows when the suspension ends. Other tabs do the same at their next request, or when the person comes back to them. When another tab has already opened a second account, a page of the suspended one never becomes the still copy below, and one that already is goes away when the person comes back to it: Início of the active account opens with "A conta {nome} está suspensa." †, and "O que você digitou não foi salvo." after it when there was text.
  - When the suspension ends, coming back to the tab opens the page of that address. New terms to accept come first.
  - Limit: without `NEXT_PUBLIC_SUPPORT_EMAIL` the sentence has no link, and this page has no other way to the support.
- **Stopped page:** when the account changes in another tab and the person still belongs to the one on the screen, which is not suspended, the page becomes a still copy: fields are read-only and can be copied, choices do not change with a tap, also the ones of the other steps and of the closed groups of a form, which all show in it †, revealed documents are hidden, passwords and typed codes are emptied, nothing is requested. Fixed bar at the bottom, at most half of the screen high (it scrolls), which never covers the field with the focus: "A conta ativa mudou em outra aba. Esta página é da conta {nome} e não salva mais nada. Se você acabou de salvar, confira nessa conta antes de digitar de novo. Copie o que precisar e recarregue.", "Recarregar", which opens Início, because what is on the screen belongs to the other account. A sheet in which nothing was changed is left out, so it does not cover the page. It is checked again when the person comes back to the tab, and dropped if they left the account, signed out or another person signed in, or if a customer is merged or anonymized in another tab. Notices on the screen go away and do not come back, including the one that a form key was changed.
- **`/financeiro/avisos?conta={id}`, and `/agenda?conta={id}` of the morning e-mail:** another account of the person asks "Abrir a conta {nome}?", "Este link é dessa conta. Você está em {atual}.", "Ficar na conta atual" / "Abrir a conta". Unknown, malformed or repeated: "Não foi possível abrir este link."

## Active state

- Active item: link has `aria-current="page"`; matches when the path equals the route or starts with `route + "/"` (`/` matches only itself).
- Sidebar: `bg-sidebar-accent text-sidebar-accent-foreground font-semibold` plus a 3 px left bar in `sidebar-primary`. Shape and weight carry the state, not color alone.
- Bottom bar: icon and label in `text-primary`, the icon on a `bg-sidebar-accent` pill, label `font-semibold`, 3 px bar on top of the item. "Mais" is active when the current route is one of its items.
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

Page header "Configurações". A card list; the whole row is the link, at least 56 px tall, icon on the left, chevron on the right. A row the role cannot open is not rendered.

| Row | Icon | Route | Description | Who sees it |
|---|---|---|---|---|
| Perfil | `UserRound` | `/configuracoes/perfil` | "Seus dados profissionais." or "Faltam {N} itens no seu perfil." ("Falta 1 item…") | everyone |
| Segurança | `ShieldCheck` | `/configuracoes/seguranca` | "Senha, verificação em duas etapas, sessões e atividade." | everyone |
| Plano e uso | `Gauge` | `/configuracoes/plano` | "Seu plano e o uso deste mês." | Titular, Administrador |
| Membros | `Users` | `/configuracoes/membros` | "Quem ajuda você e o que cada pessoa pode fazer." | everyone |
| Auditoria | `ScrollText` | `/configuracoes/auditoria` | "Histórico de alterações feitas na conta, por quem e por qual canal." | Titular, Administrador |

If the profile summary fails to load, the Perfil row keeps "Seus dados profissionais."

**Sair**, last on the page, after a border: the signed-in person's name and the button "Sair" (`variant="outline"`, icon `LogOut`, 44 px, full width at 360 px). A `<button>`, not a link. No confirmation; "Saindo…", then `/entrar`. If the API refuses: toast "Não foi possível sair. Tente de novo.", and the person stays signed in. Without an answer, a notice that stays until closed: "Não deu para confirmar se você saiu. Toque de novo em Sair. Até lá, a conta pode continuar aberta neste aparelho. Se ele não é seu e isso não funcionar, entre no Imobflix pelo seu celular e, em Segurança, encerre a sessão dele." † Leaving twice is not an error for the API.

## States

The shell itself has no loading state (static). Route-level `loading.tsx` shows the page's skeleton inside `<main>`; the nav stays visible. `error.tsx` uses the shared error state with "Tentar novamente" calling `reset()` and the link "Ir para o Início", which loads the page again from the server; also on the sign-in and sign-up pages. `not-found.tsx`: title "Página não encontrada", text "O endereço pode estar errado ou a página foi removida.", button "Ir para o Início".

**Read again on return.** A tab left behind is read again when it is seen. A page that stayed in sight, while the person used the phone, is read again when the window has the focus back, or with the first touch, key or move of the pointer after a minute without any. Never over an open sheet nor over something typed and not saved: it waits, and goes with the first touch after that. Nothing is said, and the page does not go back to its skeleton. What asks not to be read on return (the preview of a merge, the price list) is not. Limit: until the answer comes, the page shows what it had.

**Without network**, when something of the page or of the menu waits to be read, for the first time or again: "Sem conexão. Os dados são atualizados quando a internet voltar." † above the page, in every page of the shell, once. It has no button, and goes away by itself when the network is back. Coming back to a tab that did not hear that the network is back finds it out. **Sending without network fails at once**, with the text of a failure, and nothing leaves by itself later: only marking the notices of Clientes as seen waits, because nobody presses it. Limits: a sheet says it only if it has a notice of its own, and a network that is up but does not answer is a failure, with "Tentar novamente".
