# Design system

Base for every screen. Built on shadcn/ui and Tailwind v4 CSS variables. Screen specs live in `screens/`.

## Direction

- Imobflix's own look: black, white and gold, with pure gray neutrals. No brokerage or agency brand, no photos of houses as decoration.
- **Light:** white page, black text, black primary actions. Gold is only a fill, always with near-black text on it: strong gold (`sidebar-accent`) on the active or hovered sidebar item and behind the icon of the active bottom bar item, pale gold (`accent`) on hover and selected rows. Gold does not reach 3:1 on white, so in light it is never text, icon, border or focus ring.
- **Dark:** near-black page, off-white text. Gold is the highlight: primary buttons (dark text on them), links, active marks and focus ring.
- Warning is burnt orange, away from the gold, and never uses it. Warning, error and success look alike to some people with color blindness, so the icon and the text are mandatory.
- Calm and professional: flat surfaces, thin borders, no gradients or heavy shadows. Color means state (primary action, selected item, success, warning, error), never decoration.
- Dense where it pays: tables use 40 px rows and 14 px text on desktop. Friendly on the phone: 44 px touch targets, one column, primary actions within thumb reach.

## Tokens

Paste into `app/globals.css` after `@import "tailwindcss";`. `shadcn init` (style `new-york`, base color `slate`, CSS variables on) generates the `@theme inline` block; add the `success` and `warning` lines to it.

```css
@custom-variant dark (&:is(.dark *));

:root {
  --radius: 0.75rem;
  --background: oklch(1 0 0);
  --foreground: oklch(0.17 0 0);
  --card: oklch(1 0 0);
  --card-foreground: oklch(0.17 0 0);
  --popover: oklch(1 0 0);
  --popover-foreground: oklch(0.17 0 0);
  --primary: oklch(0.17 0 0);
  --primary-foreground: oklch(0.985 0 0);
  --secondary: oklch(0.945 0 0);
  --secondary-foreground: oklch(0.25 0 0);
  --muted: oklch(0.965 0 0);
  --muted-foreground: oklch(0.47 0 0);
  --accent: oklch(0.95 0.045 90);
  --accent-foreground: oklch(0.22 0.02 88);
  --destructive: oklch(0.49 0.19 22);
  --destructive-foreground: oklch(0.985 0 0);
  --success: oklch(0.5 0.12 150);
  --success-foreground: oklch(0.985 0 0);
  --warning: oklch(0.54 0.135 52);
  --warning-foreground: oklch(0.985 0 0);
  --border: oklch(0.89 0 0);
  --input: oklch(0.63 0 0);
  --ring: oklch(0.17 0 0);
  --chart-1: oklch(0.25 0 0);
  --chart-2: oklch(0.64 0.128 82);
  --chart-3: oklch(0.5 0.14 262);
  --chart-4: oklch(0.6 0.11 165);
  --chart-5: oklch(0.52 0.16 335);
  --sidebar: oklch(0.975 0 0);
  --sidebar-foreground: oklch(0.17 0 0);
  --sidebar-primary: oklch(0.17 0 0);
  --sidebar-primary-foreground: oklch(0.985 0 0);
  --sidebar-accent: oklch(0.82 0.135 88);
  --sidebar-accent-foreground: oklch(0.17 0 0);
  --sidebar-border: oklch(0.89 0 0);
  --sidebar-ring: oklch(0.17 0 0);
}

.dark {
  --background: oklch(0.145 0 0);
  --foreground: oklch(0.965 0 0);
  --card: oklch(0.2 0 0);
  --card-foreground: oklch(0.965 0 0);
  --popover: oklch(0.2 0 0);
  --popover-foreground: oklch(0.965 0 0);
  --primary: oklch(0.83 0.13 88);
  --primary-foreground: oklch(0.18 0.02 88);
  --secondary: oklch(0.28 0 0);
  --secondary-foreground: oklch(0.95 0 0);
  --muted: oklch(0.245 0 0);
  --muted-foreground: oklch(0.72 0 0);
  --accent: oklch(0.3 0.035 88);
  --accent-foreground: oklch(0.965 0 0);
  --destructive: oklch(0.71 0.17 20);
  --destructive-foreground: oklch(0.18 0.02 88);
  --success: oklch(0.74 0.14 150);
  --success-foreground: oklch(0.18 0.02 88);
  --warning: oklch(0.73 0.16 50);
  --warning-foreground: oklch(0.18 0.02 88);
  --border: oklch(0.3 0 0);
  --input: oklch(0.535 0 0);
  --ring: oklch(0.83 0.13 88);
  --chart-1: oklch(0.93 0 0);
  --chart-2: oklch(0.82 0.13 88);
  --chart-3: oklch(0.64 0.14 262);
  --chart-4: oklch(0.7 0.12 165);
  --chart-5: oklch(0.66 0.17 335);
  --sidebar: oklch(0.17 0 0);
  --sidebar-foreground: oklch(0.965 0 0);
  --sidebar-primary: oklch(0.83 0.13 88);
  --sidebar-primary-foreground: oklch(0.18 0.02 88);
  --sidebar-accent: oklch(0.32 0.045 88);
  --sidebar-accent-foreground: oklch(0.965 0 0);
  --sidebar-border: oklch(0.3 0 0);
  --sidebar-ring: oklch(0.83 0.13 88);
}

@theme inline {
  --color-success: var(--success);
  --color-success-foreground: var(--success-foreground);
  --color-warning: var(--warning);
  --color-warning-foreground: var(--warning-foreground);
  --color-destructive-foreground: var(--destructive-foreground);
  --font-sans: var(--font-geist);
}
```

Theme: Phase 0 follows the OS (`next-themes`, `attribute="class"`, `defaultTheme="system"`, no toggle yet). Reason for the dependency: it is shadcn's documented way to set `.dark` before paint, so there is no flash.

All values are inside the sRGB gamut (checked by converting OKLCH to sRGB).

### Contrast (WCAG 2.2 AA)

Text needs 4.5:1, UI parts and focus indicators 3:1. Ratios computed from the values above, rounded down.

| Pair | Light | Dark |
|---|---|---|
| foreground / background | 19.1 | 17.8 |
| foreground / card | 19.1 | 16.3 |
| foreground / muted | 17.2 | 14.6 |
| foreground / sidebar | 17.8 | 17.2 |
| muted-foreground / background | 6.7 | 7.9 |
| muted-foreground / muted | 6.1 | 6.5 |
| muted-foreground / card | 6.7 | 7.2 |
| primary-foreground / primary | 18.3 | 11.0 |
| primary (text link) / background | 19.1 | 11.6 |
| secondary-foreground / secondary | 13.5 | 12.5 |
| accent-foreground / accent | 15.0 | 12.2 |
| sidebar-accent-foreground / sidebar-accent | 10.9 | 11.5 |
| destructive (text) / background | 6.9 | 7.1 |
| destructive (text) / accent | 6.0 | 4.9 |
| destructive (text) / outline button on card (`input/30` in dark) | 6.9 | 4.7 |
| white / destructive button (`destructive/60` on card in dark, also on hover) | 6.9 | 5.8 |
| destructive-foreground / destructive | 6.6 | 6.7 |
| success (text) / card | 5.6 | 8.2 |
| warning (text) / card | 5.3 | 7.1 |
| warning (text) / secondary | 4.5 | 5.7 |
| success-foreground / success | 5.4 | 8.6 |
| warning-foreground / warning | 5.0 | 7.4 |
| input border / background (UI, 3:1) | 3.4 | 3.8 |
| input border / muted (UI, 3:1) | 3.1 | 3.1 |
| ring / background (UI, 3:1) | 19.1 | 11.6 |
| primary icon / sidebar-accent (UI, 3:1) | 10.9 | 7.5 |
| chart-1..5 / card (UI, 3:1) | 15.9, 3.4, 6.1, 3.7, 6.0 | 14.7, 10.3, 5.3, 7.1, 5.3 |

`--border` is decorative (card and table dividers) and is exempt; anything a user must see to operate (inputs, checkboxes, selects) uses `--input`. In charts, income is `chart-1` (black, off-white in dark) and expense is `chart-2` (gold). Never put text on `--chart-*` or use `--border` as the only cue.

## Typography

Geist through `next/font/google` (`variable: "--font-geist"`, `subsets: ["latin"]`, `display: "swap"`). Why: self-hosted by Next (no request to Google at runtime), full pt-BR accents, tabular figures for money and dates, and a neutral technical voice that fits data screens. Monospace (IDs, JSON) uses the system stack (`font-mono`), no second font.

| Role | Class | Size / line height |
|---|---|---|
| Page title | `text-xl font-semibold md:text-2xl` | 20/28, 24/32 |
| Section title | `text-base font-semibold` | 16/24 |
| Body (mobile) | `text-base` | 16/24 (avoids iOS zoom in inputs) |
| Body and table (≥ md) | `md:text-sm` | 14/20 |
| Caption, meta | `text-xs text-muted-foreground` | 12/16, never for essential text below 12 |

Numbers, dates and money: `tabular-nums`. Weights: 400 and 600 only.

## Spacing and layout

- Tailwind 4 px scale. Page padding `px-4` (16 px) on mobile, `md:px-6`, `lg:px-8`. Gap between sections `space-y-6`; inside cards `p-4`.
- Content max width `max-w-6xl`.
- Breakpoints: Tailwind defaults, mobile first. Design and test at 360, 768, 1280. The main pages also open at 768×1024, 1024×768 and 844×390 (`frontend/e2e/middle-sizes.ts`): a menu taller than the screen scrolls inside itself. Limits accepted: on a phone on its side the top and bottom bars take 120 of the 390 px, and from 768 px the common buttons are 36 px high, also on a tablet used by touch. Minimum supported width 360 px with no horizontal page scroll (tables scroll inside their own container only).
- Reading width: the text of a notice (`AlertDescription`) stops at 36rem (`max-w-xl`), about 80 letters, and its box keeps the width of the page. A notice with lists and buttons side by side takes `max-w-none`, and only its paragraphs keep the limit.
- Large text: at 320 px with the text of the browser at 200% nothing is cut, nothing covers another control and the page does not scroll to the side. Below `20rem` of width (`large-text:`) only the text grows, spacing stays in pixels, and buttons and badges wrap. Accepted limits: the names in the bottom bar grow with the screen and not with the text; in the top bar the kind of the account is hidden and its name may be cut; the browser cuts the chosen option of a list; and the text size set in the iPhone does not reach the page. Check a page with `largeText` and `expectNothingLost` (`frontend/e2e/large-text.ts`).
- Touch targets: 44 × 44 px on mobile (`h-11`), 36 px allowed on desktop (`md:h-9`). WCAG 2.2 minimum is 24 px; we go higher.

## Links

A text link uses `text-primary` and is always underlined, not only on hover: in light it has the color of the text. The exceptions are navigation (sidebar, bottom bar, tabs, whole rows of a list) and the numbers of the finance statements (`screens/phase-3-overview.md`).

## Focus

Every interactive element shows `focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring`. Solid color, not shadcn's default `ring-ring/50` (the 50% alpha can drop below 3:1). Never `outline-none` without this replacement. Focus is never hidden behind the sticky header or bottom bar (`scroll-padding` set on `html`, top 64 px, bottom 72 px).

## Motion

- Only color, opacity and transform. Durations: 150 ms (hover, press), 200 ms (sheet, collapse). Easing `ease-out`.
- No motion carries meaning by itself. Skeletons pulse.
- Reduced motion, in `globals.css`:

```css
@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after {
    animation-duration: 0.01ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 0.01ms !important;
    scroll-behavior: auto !important;
  }
}
```

## shadcn components for Phase 0

`npx shadcn@latest add button card table skeleton badge sheet sonner`

Nothing else until a screen needs it (Phase 1 additions below). Not installed on purpose: `sidebar` (heavy; the shell nav is a plain list, see `screens/app-shell.md`), `pagination` (our pattern is two buttons and a label, below), `dialog`.

## shadcn components for Phase 1

`npx shadcn@latest add field input label checkbox radio-group native-select textarea alert alert-dialog`

`native-select` and not `select`: the phone's own picker is better for short lists such as the 27 states. No new color token.

## Own components for Phase 1

The linked spec holds the full behavior.

| Component | Use | Spec |
|---|---|---|
| `PasswordField` | password with show/hide; live rules when new | `screens/access-shared.md` |
| `PhoneField` | Brazilian mobile, fixed +55 | `screens/access-shared.md` |
| `CodeField` | 6-digit code in one input | `screens/access-shared.md` |
| `ResendButton` | resend with countdown | `screens/access-shared.md` |
| `ConfirmDialog` | destructive confirmation, on `alert-dialog` | `screens/access-shared.md` |
| `VisibilityBadge` | "Público" / "Privado", icon and text | `screens/access-shared.md` |
| `SensitiveField` | masked value with reveal and replace | `screens/broker-profile.md` |
| `PhotoField` | image upload, public or private | `screens/broker-profile.md` |
| `TagField` | free list of tags | `screens/broker-profile.md` |
| `StepList` | steps with status | `screens/broker-profile.md` |

A component used by more than one feature lives in `components/shared`; the others stay in their feature.

## shadcn components for Phase 2

None. Dates use the native `input type="date"`, menus are sheets, upload progress is a native `<progress>`.

## Own components for Phase 2

| Component | Use | Spec |
|---|---|---|
| `MoneyField` | amount in reais, sent in cents | `screens/phase-2-shared.md` |
| `DateField` | native date, optional time and shortcuts | `screens/phase-2-shared.md` |
| `InternationalPhoneField` | country + number | `screens/phase-2-shared.md` |
| `Combobox`, `StateField`, `CityField` | text field with a list to choose from; state and city of Brazil | `screens/phase-2-shared.md` |
| `ContactSearch`, `PossibleMatches` | find a customer, avoid registering twice | `screens/phase-2-shared.md` |
| `LabelBadge`, `LabelPicker` | labels, always color and name | `screens/phase-2-shared.md` |
| `MemberPicker` | one or several members | `screens/phase-2-shared.md` |
| `Timeline` | activities and history | `screens/phase-2-shared.md` |
| `DocumentUpload` | private file with kind and progress | `screens/phase-2-contacts.md` |
| `FollowUpItem`, `FollowUpSheet` | next actions | `screens/phase-2-agenda.md` |
| `HomeBlock` | independent block on Início | `screens/phase-2-agenda.md` |
| Board column and card | drag by pointer and keyboard | `screens/phase-2-board.md` |

`FormSheet`, `RadioField`, `SensitiveField`, `TagField` and the option select move from their features to `components/shared`.

### Label colors

Eight fixed colors, the same in light and dark, always with the text in `--label-foreground`. Add them to `:root` and, as `--color-label-*`, to `@theme inline`. People choose a color, never type one.

```css
--label-foreground: oklch(0.985 0 0);
--label-gray: oklch(0.52 0.02 250);
--label-red: oklch(0.53 0.19 27);
--label-orange: oklch(0.55 0.13 48);
--label-mustard: oklch(0.53 0.1 85);
--label-green: oklch(0.5 0.12 150);
--label-blue: oklch(0.51 0.15 258);
--label-purple: oklch(0.53 0.17 300);
--label-pink: oklch(0.54 0.18 350);
```

Computed as in the table above. Text needs 4.5:1; the swatch on the card needs 3:1.

| Color | Name on screen | Text on it | Swatch on light card | Swatch on dark card |
|---|---|---|---|---|
| gray | Cinza | 5.2 | 5.5 | 3.2 |
| red | Vermelho | 5.5 | 5.7 | 3.1 |
| orange | Laranja | 4.8 | 5.0 | 3.5 |
| mustard | Mostarda | 5.1 | 5.3 | 3.3 |
| green | Verde | 5.4 | 5.6 | 3.2 |
| blue | Azul | 5.6 | 5.8 | 3.0 |
| purple | Roxo | 5.4 | 5.7 | 3.1 |
| pink | Rosa | 5.3 | 5.5 | 3.2 |

## shadcn components for Phase 3

`npx shadcn@latest add chart`

It brings Recharts, already in the brief's stack. No new color token. `progress` and `tabs` are not installed: `Meter` is a decorative bar beside written numbers, and views change through links in the URL.

## Own components for Phase 3

The behavior of all of them is in `screens/phase-3-shared.md`, except where noted.

| Component | Use |
|---|---|
| `Money` | amount in reais, with sign and accessible text |
| `StatusBadge` | state with icon and text |
| `Meter` | bar for a share of a limit |
| `Statement` | lines that add up to a result, with Total and Efetivado (`screens/phase-3-overview.md`) |
| `FinanceHeader`, `BookPicker`, `PeriodPicker` | title, book and period, in the URL |
| `FinanceNav` | navigation inside Financeiro |
| `FileField` | file that is not an image (`screens/phase-3-import.md`) |

`Money`, `StatusBadge` and `Meter` go in `components/shared`, because other areas also show amounts and states; the others stay in the finance feature. `MoneyField` is the one of Phase 2.

## Shared patterns (`components/shared`)

**Page header** — `<header>` with `h1` (page title), optional one-line description (`text-sm text-muted-foreground`), optional actions on the right (≥ md) or below the title (mobile). One `h1` per page. Breadcrumb not needed in Phase 0.

**Empty state** — centered in the content area, `py-12`: a 24 px lucide icon in `text-muted-foreground` (`aria-hidden`), title (`text-base font-semibold`), one sentence, optional one action. No illustration.

**Error state with retry** — same layout as empty. Icon `CircleAlert` in `text-destructive`. Title "Não foi possível carregar", sentence from the screen spec, button "Tentar novamente" (`variant="outline"`) that calls the query's `refetch`. Container has `role="alert"`. While retrying, the button shows "Tentando…" and is disabled. Never show stack traces or raw codes.

**Loading skeleton** — `Skeleton` blocks in `bg-muted` (gray, never gold) shaped like the final content (same row count as `per_page`, max 10 visible). Container `aria-busy="true"` and a visually hidden "Carregando…". No spinner for page loads; show the skeleton only after 200 ms to avoid flicker.

**Pagination** — below the list: "Página 2 de 7 · 134 registros" (`text-sm text-muted-foreground`, `aria-live="polite"`) and two buttons "Anterior" / "Próxima" (`variant="outline"`, icon + text, `rel` not needed). Disabled (not hidden) at the ends. Page lives in the URL as `?pagina=N` (nuqs, `parseAsInteger.withDefault(1)`, `history: "push"`). After a page change, focus moves to the list heading. Hidden when `total` fits in one page.

**Toasts** — `sonner`, bottom-center on mobile (above the bottom bar and the floating button, also with large text), bottom-right on desktop, in the corner, and above the buttons of a sheet only while one is open. A pointer that stays on a notice stops its clock: higher up, it would be where "Salvar" was. Their letters grow with the text of the browser; with large text the buttons go below, and a text taller than the screen scrolls inside the notice. A touch that closes a notice, or that the browser takes to scroll it, does not stop the clock of the others. Only for results of user actions, never for load errors (those use the error state).
