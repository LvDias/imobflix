# Design system

Base for every screen. Built on shadcn/ui and Tailwind v4 CSS variables. Screen specs live in `screens/`.

## Direction

- Imobflix's own look: cool slate neutrals with one deep teal ("petróleo") as the only brand color. No brokerage or agency brand, no photos of houses as decoration.
- Calm and professional: flat surfaces, thin borders, no gradients or heavy shadows. Color means state (primary action, success, warning, error), never decoration.
- Dense where it pays: tables use 40 px rows and 14 px text on desktop. Friendly on the phone: 44 px touch targets, one column, primary actions within thumb reach.

## Tokens

Paste into `app/globals.css` after `@import "tailwindcss";`. `shadcn init` (style `new-york`, base color `slate`, CSS variables on) generates the `@theme inline` block; add the `success` and `warning` lines to it.

```css
@custom-variant dark (&:is(.dark *));

:root {
  --radius: 0.5rem;
  --background: oklch(0.99 0.003 240);
  --foreground: oklch(0.21 0.02 250);
  --card: oklch(1 0 0);
  --card-foreground: oklch(0.21 0.02 250);
  --popover: oklch(1 0 0);
  --popover-foreground: oklch(0.21 0.02 250);
  --primary: oklch(0.47 0.08 195);
  --primary-foreground: oklch(0.99 0.003 240);
  --secondary: oklch(0.95 0.01 195);
  --secondary-foreground: oklch(0.27 0.04 200);
  --muted: oklch(0.96 0.006 240);
  --muted-foreground: oklch(0.48 0.02 250);
  --accent: oklch(0.94 0.02 195);
  --accent-foreground: oklch(0.27 0.04 200);
  --destructive: oklch(0.53 0.2 27);
  --destructive-foreground: oklch(0.99 0.003 240);
  --success: oklch(0.5 0.12 150);
  --success-foreground: oklch(0.99 0.003 240);
  --warning: oklch(0.52 0.11 65);
  --warning-foreground: oklch(0.99 0.003 240);
  --border: oklch(0.89 0.008 240);
  --input: oklch(0.64 0.015 240);
  --ring: oklch(0.47 0.08 195);
  --chart-1: oklch(0.47 0.08 195);
  --chart-2: oklch(0.58 0.13 40);
  --chart-3: oklch(0.5 0.1 265);
  --chart-4: oklch(0.62 0.12 140);
  --chart-5: oklch(0.56 0.14 330);
  --sidebar: oklch(0.97 0.005 240);
  --sidebar-foreground: oklch(0.21 0.02 250);
  --sidebar-primary: oklch(0.47 0.08 195);
  --sidebar-primary-foreground: oklch(0.99 0.003 240);
  --sidebar-accent: oklch(0.94 0.02 195);
  --sidebar-accent-foreground: oklch(0.27 0.04 200);
  --sidebar-border: oklch(0.89 0.008 240);
  --sidebar-ring: oklch(0.47 0.08 195);
}

.dark {
  --background: oklch(0.17 0.012 250);
  --foreground: oklch(0.96 0.005 240);
  --card: oklch(0.21 0.014 250);
  --card-foreground: oklch(0.96 0.005 240);
  --popover: oklch(0.21 0.014 250);
  --popover-foreground: oklch(0.96 0.005 240);
  --primary: oklch(0.76 0.11 190);
  --primary-foreground: oklch(0.19 0.03 200);
  --secondary: oklch(0.27 0.02 200);
  --secondary-foreground: oklch(0.95 0.005 240);
  --muted: oklch(0.25 0.014 250);
  --muted-foreground: oklch(0.72 0.015 245);
  --accent: oklch(0.29 0.03 195);
  --accent-foreground: oklch(0.95 0.005 240);
  --destructive: oklch(0.7 0.17 25);
  --destructive-foreground: oklch(0.19 0.03 200);
  --success: oklch(0.74 0.14 150);
  --success-foreground: oklch(0.19 0.03 200);
  --warning: oklch(0.8 0.13 75);
  --warning-foreground: oklch(0.19 0.03 200);
  --border: oklch(0.3 0.012 250);
  --input: oklch(0.5 0.015 250);
  --ring: oklch(0.76 0.11 190);
  --chart-1: oklch(0.76 0.11 190);
  --chart-2: oklch(0.75 0.13 50);
  --chart-3: oklch(0.72 0.11 265);
  --chart-4: oklch(0.78 0.13 140);
  --chart-5: oklch(0.74 0.13 330);
  --sidebar: oklch(0.19 0.013 250);
  --sidebar-foreground: oklch(0.96 0.005 240);
  --sidebar-primary: oklch(0.76 0.11 190);
  --sidebar-primary-foreground: oklch(0.19 0.03 200);
  --sidebar-accent: oklch(0.29 0.03 195);
  --sidebar-accent-foreground: oklch(0.95 0.005 240);
  --sidebar-border: oklch(0.3 0.012 250);
  --sidebar-ring: oklch(0.76 0.11 190);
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

Text needs 4.5:1, UI parts and focus indicators 3:1. Ratios computed from the values above.

| Pair | Light | Dark |
|---|---|---|
| foreground / background | 17.2 | 17.0 |
| foreground / card | 17.7 | 15.8 |
| foreground / muted | 15.8 | 14.2 |
| foreground / sidebar | 16.2 | 16.4 |
| muted-foreground / background | 6.3 | 7.7 |
| muted-foreground / muted | 5.8 | 6.5 |
| muted-foreground / card | 6.5 | 7.2 |
| primary-foreground / primary | 6.4 | 9.0 |
| primary (text link) / background | 6.4 | 9.3 |
| secondary-foreground / secondary | 12.9 | 12.9 |
| accent-foreground / accent (also sidebar-accent) | 12.6 | 12.1 |
| destructive (text) / background | 5.7 | 6.6 |
| destructive-foreground / destructive | 5.7 | 6.4 |
| success (text) / card | 5.7 | 8.1 |
| warning (text) / card | 5.7 | 9.3 |
| success-foreground / success | 5.5 | 8.4 |
| warning-foreground / warning | 5.5 | 9.7 |
| input border / background (UI, 3:1) | 3.3 | 3.2 |
| ring / background (UI, 3:1) | 6.4 | 9.3 |
| chart-1..5 / card (UI, 3:1) | 6.6, 4.5, 6.1, 3.5, 5.0 | 8.6, 7.7, 7.1, 9.2, 7.2 |

`--border` is decorative (card and table dividers) and is exempt; anything a user must see to operate (inputs, checkboxes, selects) uses `--input`. Never put text on `--chart-*` or use `--border` as the only cue.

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
- Breakpoints: Tailwind defaults, mobile first. Design and test at 360, 768, 1280. Minimum supported width 360 px with no horizontal page scroll (tables scroll inside their own container only).
- Touch targets: 44 × 44 px on mobile (`h-11`), 36 px allowed on desktop (`md:h-9`). WCAG 2.2 minimum is 24 px; we go higher.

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
--label-foreground: oklch(0.99 0.003 240);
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
| gray | Cinza | 5.3 | 5.5 | 3.2 |
| red | Vermelho | 5.7 | 5.8 | 3.0 |
| orange | Laranja | 5.0 | 5.1 | 3.5 |
| mustard | Mostarda | 5.2 | 5.3 | 3.3 |
| green | Verde | 5.5 | 5.7 | 3.1 |
| blue | Azul | 5.7 | 5.8 | 3.0 |
| purple | Roxo | 5.5 | 5.7 | 3.1 |
| pink | Rosa | 5.4 | 5.6 | 3.2 |

## shadcn components for Phase 3

`npx shadcn@latest add chart`

It brings Recharts, already in the brief's stack. No new color token. `progress` and `tabs` are not installed: `Meter` is a decorative bar beside written numbers, and views change through links in the URL.

## Own components for Phase 3

The behavior of all of them is in `screens/phase-3-shared.md`, except where noted.

| Component | Use |
|---|---|
| `Money` | amount in reais, with sign and accessible text |
| `MoneyField` | amount input, filled from the cents |
| `StatusBadge` | state with icon and text |
| `Meter` | bar for a share of a limit |
| `Statement` | lines that add up to a result, with Total and Efetivado (`screens/phase-3-overview.md`) |
| `FinanceHeader`, `BookPicker`, `PeriodPicker` | title, book and period, in the URL |
| `FinanceNav` | navigation inside Financeiro |
| `FileField` | file that is not an image (`screens/phase-3-import.md`) |

`Money`, `MoneyField`, `StatusBadge` and `Meter` go in `components/shared`, because other areas also show amounts and states; the others stay in the finance feature.

## Shared patterns (`components/shared`)

**Page header** — `<header>` with `h1` (page title), optional one-line description (`text-sm text-muted-foreground`), optional actions on the right (≥ md) or below the title (mobile). One `h1` per page. Breadcrumb not needed in Phase 0.

**Empty state** — centered in the content area, `py-12`: a 24 px lucide icon in `text-muted-foreground` (`aria-hidden`), title (`text-base font-semibold`), one sentence, optional one action. No illustration.

**Error state with retry** — same layout as empty. Icon `CircleAlert` in `text-destructive`. Title "Não foi possível carregar", sentence from the screen spec, button "Tentar novamente" (`variant="outline"`) that calls the query's `refetch`. Container has `role="alert"`. While retrying, the button shows "Tentando…" and is disabled. Never show stack traces or raw codes.

**Loading skeleton** — `Skeleton` blocks shaped like the final content (same row count as `per_page`, max 10 visible). Container `aria-busy="true"` and a visually hidden "Carregando…". No spinner for page loads; show the skeleton only after 200 ms to avoid flicker.

**Pagination** — below the list: "Página 2 de 7 · 134 registros" (`text-sm text-muted-foreground`, `aria-live="polite"`) and two buttons "Anterior" / "Próxima" (`variant="outline"`, icon + text, `rel` not needed). Disabled (not hidden) at the ends. Page lives in the URL as `?pagina=N` (nuqs, `parseAsInteger.withDefault(1)`, `history: "push"`). After a page change, focus moves to the list heading. Hidden when `total` fits in one page.

**Toasts** — `sonner`, bottom-center on mobile (above the bottom bar), bottom-right on desktop. Only for results of user actions, never for load errors (those use the error state).
