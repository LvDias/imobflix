import type { Browser, BrowserContext, Locator, Page } from "@playwright/test";
import type { components, paths } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expectNothingLost, largeText } from "./large-text";
import { expect, financeBooks, owner, test } from "./test";

type Reading = paths["/api/dashboard-numbers"]["post"];
type Asked = Reading["requestBody"]["content"]["application/json"]["cards"][number];
type Panel = components["schemas"]["DashboardDto"];
type Numbers = Reading["responses"]["200"]["content"]["application/json"]["data"][number];

const months = ["Janeiro", "Fevereiro", "Março", "Abril", "Maio", "Junho", "Julho", "Agosto", "Setembro", "Outubro", "Novembro", "Dezembro"];
const labels: Record<string, string> = { income: "Receitas", expense: "Gastos", result: "Resultado", count: "Quantidade" };
const totals: Record<string, number> = { income: 4_300_000, expense: 1_471_000, result: 2_829_000, count: 26 };
const parts: Record<string, [string, number][]> = {
  category: [["Equipe", 420_000], ["Marketing e anúncios em portais de imóveis de todo o estado", 410_000], ["Impostos", 380_000], ["Escritório", 155_000], ["Transporte", 86_000], ["Outros", 20_000]],
  stage: [["Novo", 9], ["Em contato", 7], ["Visita", 5], ["Proposta", 3], ["Documentação", 2]],
};

const creditCard: NonNullable<Numbers["credit_card"]> = {
  name: "Cartão Azul de um banco com o nome bem comprido",
  limit: 800_000,
  available: -35_000,
  invoice: { closing_on: "2026-12-05", due_on: "2026-12-12", status: "late", total: 134_000, pending: 9_000, pending_count: 1, settled: 125_000 },
};
const nothing = { state: "ok", from: null, to: null, group_label: null, rows: null, is_whole: true, covers_everything: true, undated: null, counted: null } as const;

function numbersOf({ id, source, measures, group_by, period }: Asked): Numbers {
  if (source === "credit_card") return { ...nothing, id, unit: "cents", columns: [{ label: "Fatura", total: creditCard.invoice.pending, previous_total: null }], credit_card: creditCard };
  const isYear = period === "this_year";
  const values = (month: number) => measures.map((measure) => (measure === "count" ? month % 5 : totals[measure] - month * 90_000));
  return {
    id,
    state: "ok",
    unit: source === "finance_results" ? "cents" : "count",
    from: period ? (isYear ? "2026-01-01" : "2026-12-01") : null,
    to: period ? "2026-12-31" : null,
    group_label: { month: "Mês", category: "Categoria", stage: "Etapa" }[group_by as string] ?? null,
    columns: measures.map((measure) => ({
      label: labels[measure],
      total: totals[measure],
      previous_total: period === "this_month" ? totals[measure] - 120_000 : null,
    })),
    rows:
      group_by === "month"
        ? months.map((label, index) => ({ key: `2026-${String(index + 1).padStart(2, "0")}`, label: `${label} de 2026`, values: values(index) }))
        : group_by
          ? parts[group_by].map(([label, value]) => ({ key: label, label, values: [value] }))
          : null,
    is_whole: true,
    covers_everything: true,
    undated: null,
    counted: null,
    credit_card: null,
  };
}

const day = "2026-12-25T12:00:00Z";
const panelOf = (id: string, { name, cards }: Pick<Panel, "name" | "cards">): Panel => ({ id, name, cards, version: 1, created_at: day, updated_at: day });

async function open(page: Page, change: (numbers: Numbers) => Numbers = (numbers) => numbers, creditCards: { id: string; name: string; invoice: { due_on: string } }[] = [], panels: Panel[] = []) {
  await page.route("**/api/dashboard-numbers", (route) => {
    const { cards } = route.request().postDataJSON() as { cards: Asked[] };
    return route.fulfill({ json: { data: cards.map((card) => change(numbersOf(card))) } });
  });
  await page.route("**/api/finance/books/*/cards", (route) => route.fulfill({ json: { data: creditCards } }));
  await page.route("**/api/finance/books/*/catalog", (route) =>
    route.fulfill({ json: { data: { accounts: [], cards: [], ids_with_entries: [], subcategories: [], categories: [{ id: "marketing", name: "Marketing e anúncios em portais de imóveis", group: "expense", version: 1 }] } } }),
  );
  await page.route("**/api/dashboards", (route) => {
    if (route.request().method() === "GET") return route.fulfill({ json: { data: panels } });
    const made = panelOf(panels.length ? `painel-${panels.length + 1}` : "painel", route.request().postDataJSON());
    panels = [...panels, made];
    return route.fulfill({ status: 201, json: { data: made } });
  });
  await page.route("**/api/dashboards/*", (route) => {
    const id = new URL(route.request().url()).pathname.split("/").at(-1)!;
    if (route.request().method() === "DELETE") {
      panels = panels.filter((each) => each.id !== id);
      return route.fulfill({ status: 204 });
    }
    const { version, ...change } = route.request().postDataJSON() as Pick<Panel, "name" | "cards" | "version">;
    const changed = { ...panelOf(id, change), version: version + 1 };
    panels = panels.map((each) => (each.id === id ? changed : each));
    return route.fulfill({ json: { data: changed } });
  });
  await page.goto("/painel");
  await expect(page.getByRole("heading", { level: 1, name: panels[0]?.name ?? "Painel" })).toBeVisible();
}

// The page before this one stays in the document, hidden, with sections of its own.
const cardsOf = (page: Page) => page.locator("main section").filter({ visible: true });
const chartOf = (page: Page) => page.getByRole("img", { name: /^Receitas e gastos por mês, 2026\./ });
const amountsOf = (page: Page) => chartOf(page).locator(".recharts-yAxis-tick-labels text");

for (const width of [360, 768, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the panel has its eight cards and no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await open(page);
      await expect(cardsOf(page)).toHaveCount(8);
      await expect(page.getByText("65,79%")).toBeVisible();
      await expect(amountsOf(page).first()).toBeVisible();
      await expectAccessible(page, width);
      const widths = await cardsOf(page).evaluateAll((cards) => cards.map((card) => Math.round(card.getBoundingClientRect().width)));
      // One column on the phone, two cards in a line from the tablet and four on a computer.
      if (width === 360) expect(new Set(widths).size).toBe(1);
      if (width === 768) expect(widths[4]).toBe(widths[0]);
      if (width === 1280) expect(widths[4]).toBeGreaterThan(widths[0] * 1.9);
      await page.getByRole("button", { name: /^Ver em tabela ?: Receitas e gastos por mês$/ }).click();
      await expect(page.getByRole("table", { name: "Receitas e gastos por mês" }).getByRole("row")).toHaveCount(13);
      await expectAccessible(page, width);
    });
  }
}

test("nothing of the panel is lost at 320px with large text", async ({ page }) => {
  await largeText(page);
  await open(page);
  await expect(chartOf(page)).toBeVisible();
  await expect(amountsOf(page)).toHaveCount(0);
  await expectNothingLost(page, page.getByRole("button", { name: "Atualizar" }));
  await expectNumbersInside(page);
  const months = await chartOf(page).locator(".recharts-xAxis-tick-labels text").evaluateAll((texts) => texts.map((text) => text.getBoundingClientRect()).map(({ left, right }) => ({ left, right })));
  expect(months.length).toBeGreaterThan(1);
  for (const [index, { left }] of months.slice(1).entries()) expect(left).toBeGreaterThanOrEqual(months[index].right);
});

test("a card without access says it, at 320px with large text too", async ({ page }) => {
  await largeText(page);
  await open(page, (numbers) => (numbers.id === "income" ? { ...numbers, state: "no_access", columns: [], rows: null } : numbers));
  await expect(page.getByText("Você não tem mais acesso a estes dados.")).toHaveCount(2);
  await expectNothingLost(page);
});

test("on a phone one number is in a line, and the chart comes sooner", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await open(page);
  for (const [name, text] of [["Receitas", "Receitas"], ["Quanto sobra de cada receita", "Quanto sobra de cada receita"]]) {
    const card = cardOf(page, name);
    const title = await boxOf(card.getByRole("heading", { name: text }));
    const number = await boxOf(card.locator(".text-2xl"));
    expect(number.x).toBeGreaterThan(title.x + title.width);
    expect(number.y).toBeLessThan(title.y + title.height);
    expect((await boxOf(card)).height).toBeLessThan(130);
  }
  const chart = cardOf(page, "Receitas e gastos por mês");
  // As tall as they would be on a computer, the four numbers alone would take 640.
  expect((await boxOf(chart)).y - (await boxOf(cardOf(page, "Receitas"))).y).toBeLessThan(560);
  await expect(page.getByRole("button", { name: "Baixar em planilha: Receitas", exact: true })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Baixar em planilha: Gastos por categoria" })).toBeVisible();
  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(page.getByRole("button", { name: "Baixar em planilha: Receitas", exact: true })).toBeVisible();
});

// A number wider than its card may still be on the screen: nothing cuts it there.
// The buttons stay out: expectNothingLost measures them, and one may be hidden or have a part only for who hears it.
async function expectNumbersInside(page: Page) {
  const left = await page.locator("main section .font-semibold:not(button)").evaluateAll((all) =>
    all.flatMap((each) => {
      const card = each.closest("section")!.getBoundingClientRect();
      const range = document.createRange();
      range.selectNodeContents(each);
      const { left, right } = range.getBoundingClientRect();
      return left < card.left || right > card.right ? [each.textContent] : [];
    }),
  );
  expect(left).toEqual([]);
}

const withNothing = (numbers: Numbers): Numbers => ({
  ...numbers,
  columns: numbers.columns.map((column) => ({ ...column, total: 0, previous_total: null })),
  rows: numbers.rows && numbers.rows.map((row) => ({ ...row, values: row.values.map(() => 0) })),
});

for (const width of [360, 1280]) {
  test(`who has no number yet reads what fills the panel at ${width}px, with no axe violations`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await open(page, withNothing);
    await expect(page.getByText("Ainda não há números para mostrar neste livro.")).toBeVisible();
    await expect(cardsOf(page)).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Novo lançamento" })).toBeInViewport();
    await expectAccessible(page, width);
  });
}

test("nothing of the first panel is lost at 320px with large text", async ({ page }) => {
  await largeText(page);
  await open(page, withNothing);
  await expect(page.getByText("Ainda não há números para mostrar neste livro.")).toBeVisible();
  await expectNothingLost(page, page.getByRole("link", { name: "Novo lançamento" }));
});

test("the menu leads to the panel on a phone", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await open(page);
  await page.goto("/");
  await page.getByRole("button", { name: "Mais", exact: true }).click();
  await page.getByRole("dialog", { name: "Mais opções" }).getByRole("link", { name: "Painel" }).click();
  await expect(page).toHaveURL(/\/painel$/);
  await expect(cardsOf(page)).toHaveCount(8);
});

const titlesOf = (page: Page) => cardsOf(page).getByRole("heading", { level: 2 });
const handleOf = (page: Page, name: string) => page.getByRole("region", { name, exact: true }).locator('[title="Arraste para mover"]');

// The shadow that shows where the card in the hand will land.
const placeOf = (page: Page) => page.locator("[data-place]");
const cardOf = (page: Page, name: string) => page.getByRole("region", { name, exact: true });

async function boxOf(place: Locator) {
  const box = await place.boundingBox();
  if (!box) throw new Error("It is not on the screen");
  return { ...box, middle: { x: box.x + box.width / 2, y: box.y + box.height / 2 } };
}

async function edit(page: Page) {
  await open(page);
  await expect(cardsOf(page)).toHaveCount(8);
  await page.getByRole("button", { name: "Editar painel" }).click();
  await expect(page.getByRole("heading", { name: "Editar painel" })).toBeFocused();
}

for (const width of [360, 768, 1280]) {
  test(`the panel is edited at ${width}px, with no axe violations in the page and in its sheets`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await edit(page);
    await expectAccessible(page, width);
    await page.getByRole("button", { name: "Ajustar Resultado" }).click();
    const sheet = page.getByRole("dialog", { name: "Ajustar cartão" });
    await expectAccessible(page, width);
    await sheet.getByRole("radio", { name: "Colunas por mês" }).click();
    await sheet.getByRole("button", { name: "Aplicar" }).click();
    await expect(page.getByRole("button", { name: "Ajustar Resultado" })).toBeFocused();
    await page.getByRole("button", { name: "Pôr cartão" }).click();
    await expect(page.getByRole("dialog", { name: "Pôr cartão" }).getByRole("listitem").filter({ hasText: "Gastos por categoria" }).locator("svg")).toBeVisible();
    await expectAccessible(page, width);
    await page.getByRole("dialog", { name: "Pôr cartão" }).getByRole("button", { name: /^Pôr ?: Receitas por categoria$/ }).click();
    const added = page.getByRole("region", { name: "Receitas por categoria" });
    if (width >= 768) {
      // With the mouse it comes along, until a click puts it.
      await expect(placeOf(page)).toBeVisible();
      await page.mouse.down();
      await page.mouse.up();
      await expect(placeOf(page)).toHaveCount(0);
    }
    await expect(added).toBeFocused();
    await expect(added).toBeInViewport();
    // The bar of the editing goes along: saving is at hand from the last card too.
    await page.getByRole("button", { name: "Pronto" }).click();
    await expect(page.getByText("Painel salvo.")).toBeVisible();
    await expect(cardsOf(page)).toHaveCount(9);
    await expect(page.getByRole("img", { name: /^Resultado, 2026\./ })).toBeVisible();
    await expect(added.getByText("Equipe")).toBeVisible();
  });
}

test("a card goes with the mouse, and Escape gives everything back", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await edit(page);
  const start = await boxOf(handleOf(page, "Resultado"));
  const before = await boxOf(cardOf(page, "Resultado"));
  const target = await boxOf(cardOf(page, "Receitas"));
  const drag = async () => {
    await page.mouse.move(start.middle.x, start.middle.y);
    await page.mouse.down();
    await page.mouse.move(start.middle.x - 37, start.middle.y + 23, { steps: 4 });
    await expect(placeOf(page)).toBeVisible();
    // It is where the hand is, and not in a place of the grid.
    await expect.poll(async () => Math.round((await boxOf(cardOf(page, "Resultado"))).x - before.x)).toBe(-37);
    await page.mouse.move(target.middle.x, target.middle.y, { steps: 8 });
    await expect(placeOf(page)).toHaveCSS("order", "0");
  };
  await drag();
  await page.keyboard.press("Escape");
  await page.mouse.up();
  await expect(placeOf(page)).toHaveCount(0);
  await expect(titlesOf(page).nth(0)).toHaveText("Receitas");
  await expect(page.getByRole("heading", { name: "Editar painel" })).toBeVisible();
  await expect.poll(async () => Math.round((await boxOf(cardOf(page, "Resultado"))).x - before.x)).toBe(0);
  await drag();
  await page.mouse.up();
  await expect(titlesOf(page).nth(0)).toHaveText("Resultado");
  await expect(titlesOf(page).nth(1)).toHaveText("Receitas");
});

test("a card is pulled by its corner, and no card is laid over another", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await edit(page);
  const card = cardOf(page, "Receitas");
  const before = await boxOf(card);
  await page.mouse.move(before.x + before.width, before.y + before.height);
  await page.mouse.down();
  await page.mouse.move(before.x + before.width + 150, before.y + before.height + 90, { steps: 6 });
  await expect(placeOf(page)).toBeVisible();
  await expect.poll(async () => Math.round((await boxOf(card)).width - before.width)).toBe(150);
  await page.mouse.up();
  await expect(placeOf(page)).toHaveCount(0);
  await expect(page.getByText(/^Receitas: posição 1 de 8, largura \d+ de 12, altura \d+ de 12\.$/)).toBeAttached();
  expect((await boxOf(card)).height).toBeGreaterThan(before.height + 50);
  const boxes = await cardsOf(page).evaluateAll((cards) => cards.map((each) => each.getBoundingClientRect()).map(({ left, right, top, bottom }) => ({ left, right, top, bottom })));
  for (const [index, a] of boxes.entries())
    for (const b of boxes.slice(index + 1)) expect(a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top).toBe(true);
});

test("a new card is born under the mouse, and one press gives its place and its size", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await edit(page);
  const first = await boxOf(cardOf(page, "Receitas"));
  const put = async () => {
    await page.getByRole("button", { name: "Pôr cartão" }).click();
    await page.getByRole("dialog", { name: "Pôr cartão" }).getByRole("button", { name: /^Pôr ?: Receitas por categoria$/ }).click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(placeOf(page)).toBeVisible();
  };
  await put();
  await page.keyboard.press("Escape");
  await expect(cardsOf(page)).toHaveCount(8);
  await expect(page.getByRole("heading", { name: "Editar painel" })).toBeFocused();
  await put();
  await page.mouse.move(first.x + 28, first.y + 22, { steps: 6 });
  await expect(placeOf(page)).toHaveCSS("order", "0");
  await page.mouse.down();
  await page.mouse.move(first.x + 500, first.y + 330, { steps: 8 });
  await page.mouse.up();
  await expect(titlesOf(page).nth(0)).toHaveText("Receitas por categoria");
  await expect(cardOf(page, "Receitas por categoria")).toBeFocused();
  expect((await boxOf(cardOf(page, "Receitas por categoria"))).width).toBeGreaterThan(first.width * 1.5);
});

test("nothing of the editing is lost at 320px with large text", async ({ page }) => {
  await largeText(page);
  await edit(page);
  await expectNothingLost(page, page.getByRole("button", { name: "Pronto" }));
  await page.getByRole("button", { name: "Pôr cartão" }).click();
  await expect(page.getByRole("dialog", { name: "Pôr cartão" })).toBeVisible();
  await expectNothingLost(page);
});

for (const [name, mark] of [
  ["Linhas", ".recharts-line-curve"],
  ["Área", ".recharts-area-area"],
]) {
  test(`the months are drawn as ${name}, with no axe violations`, async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await edit(page);
    await page.getByRole("button", { name: "Ajustar Receitas e gastos por mês" }).click();
    await page.getByRole("radio", { name, exact: true }).click();
    await page.getByRole("button", { name: "Aplicar" }).click();
    await expect(chartOf(page).locator(mark)).toHaveCount(2);
    await expectAccessible(page, 360);
  });
}

for (const chart of ["line", "area"] as const) {
  test(`the only month with a value is seen, as ${chart}`, async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    const cards: Panel["cards"] = [
      { id: "result", kind: "numbers", title: "Resultado", width: 6, height: 8, chart, source: "finance_results", measures: ["result"], group_by: "month", period: "this_year", filter: { book_id: "empresa" } },
    ];
    const onlyJanuary = (numbers: Numbers): Numbers => ({ ...numbers, rows: numbers.rows && numbers.rows.map((row, index) => (index ? { ...row, values: [null] } : row)) });
    await open(page, onlyJanuary, undefined, [panelOf("a", { name: "Janeiro", cards })]);
    await expect(page.getByRole("img", { name: /^Resultado, 2026\./ }).locator("circle")).toHaveCount(1);
  });
}

test("an amount of millions is in one line in a quarter of the line", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await open(page, (numbers) => (numbers.id === "income" ? { ...numbers, columns: numbers.columns.map((column) => ({ ...column, total: 12_345_678_900 })) } : numbers));
  const amount = cardOf(page, "Receitas").locator(".text-2xl");
  await expect(amount).toContainText("123.456.789,00");
  expect((await boxOf(amount)).height).toBeLessThan(40);
  await expectNumbersInside(page);
});

type Touch = (type: "start" | "move" | "end", x: number, y: number) => Promise<unknown>;

// Chromium takes a real touch, and then the page only scrolls if the handle lets it. WebKit has no such thing for a test:
// there the page gets the same events from a script, which prove the dragging but not that the finger does not scroll.
async function touchOf(context: BrowserContext, page: Page, browserName: string): Promise<Touch> {
  if (browserName === "chromium") {
    const client = await context.newCDPSession(page);
    const names = { start: "touchStart", move: "touchMove", end: "touchEnd" } as const;
    return (type, x, y) => client.send("Input.dispatchTouchEvent", { type: names[type], touchPoints: type === "end" ? [] : [{ x, y }] });
  }
  return (type, x, y) =>
    page.evaluate(
      ([name, clientX, clientY]) => {
        const event = { bubbles: true, isPrimary: true, pointerId: 1, pointerType: "touch", button: 0, clientX, clientY };
        document.elementFromPoint(clientX, clientY)?.dispatchEvent(new PointerEvent(name, event));
      },
      [{ start: "pointerdown", move: "pointermove", end: "pointerup" }[type], x, y] as const,
    );
}

async function onPhone(browser: Browser, baseURL: string | undefined, scene: (page: Page, context: BrowserContext) => Promise<void>) {
  const context = await browser.newContext({ baseURL, hasTouch: true, viewport: { width: 390, height: 800 }, reducedMotion: "reduce" });
  const page = await context.newPage();
  await page.route("**/api/me", (route) => route.fulfill({ json: { data: owner } }));
  await page.route("**/api/finance/books", (route) => route.fulfill({ json: { data: financeBooks } }));
  await edit(page);
  await scene(page, context);
  await context.close();
}

test("a card is dragged with the finger on a phone, and the page does not scroll under it", async ({ browser, browserName, baseURL }) => {
  await onPhone(browser, baseURL, async (page, context) => {
    const touch = await touchOf(context, page, browserName);
    const handle = await handleOf(page, "Gastos").boundingBox();
    const above = await page.getByRole("region", { name: "Receitas", exact: true }).boundingBox();
    if (!handle || !above) throw new Error("The cards are not on the screen");
    const x = handle.x + handle.width / 2;
    const from = handle.y + handle.height / 2;
    const to = above.y + above.height / 2;
    const scrolled = await page.evaluate(() => window.scrollY);
    await touch("start", x, from);
    for (const share of [0.3, 0.6, 1]) await touch("move", x, from + (to - from) * share);
    await expect(placeOf(page)).toHaveCSS("order", "0");
    expect(await page.evaluate(() => window.scrollY)).toBe(scrolled);
    await touch("end", x, to);
    await expect(titlesOf(page).nth(0)).toHaveText("Gastos");
  });
});

test("a card is pulled by the middle of its bottom with the finger on a phone", async ({ browser, browserName, baseURL }) => {
  await onPhone(browser, baseURL, async (page, context) => {
    const touch = await touchOf(context, page, browserName);
    const card = await boxOf(cardOf(page, "Receitas"));
    const bottom = card.y + card.height - 2;
    // What the page was told, to say why when it fails: a touch taken by the browser ends with "pointercancel".
    await page.evaluate(() => {
      const told: string[] = [];
      Object.assign(window, { told });
      for (const name of ["pointerdown", "pointermove", "pointerup", "pointercancel", "blur", "resize"])
        window.addEventListener(name, (event) => told.push(event instanceof PointerEvent ? `${name} ${Math.round(event.clientY)}` : name), true);
    });
    // The browser knows where a finger does not scroll only after it has drawn.
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    await touch("start", card.middle.x, bottom);
    for (const share of [0.5, 1]) await touch("move", card.middle.x, bottom + 120 * share);
    await expect(placeOf(page)).toBeVisible();
    await touch("end", card.middle.x, bottom + 120);
    await expect(placeOf(page)).toHaveCount(0);
    const told = await page.evaluate(() => (window as unknown as { told: string[] }).told.join(", "));
    expect(Math.round((await boxOf(cardOf(page, "Receitas"))).height - card.height), told).toBeGreaterThan(100);
  });
});

for (const width of [360, 1280]) {
  test(`a card is made with a formula at ${width}px, by the names offered, with no axe violations`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await edit(page);
    await page.getByRole("button", { name: "Pôr cartão" }).click();
    await page.getByRole("button", { name: /^Criar com fórmula/ }).click();
    const sheet = page.getByRole("dialog", { name: "Criar com fórmula" });
    const field = sheet.getByRole("combobox", { name: "Fórmula" });
    await expect(field).toBeFocused();
    await page.keyboard.type("rec");
    await expect(sheet.getByRole("listbox", { name: "Sugestões" })).toBeInViewport();
    await expectAccessible(page, width);
    await page.keyboard.press("Enter");
    await page.keyboard.type("-ga");
    await sheet.getByRole("option", { name: /^Gastos cart/ }).click();
    await expect(field).toHaveValue("=[Receitas]-[Gastos]");
    await expect(field).toBeFocused();
    await expect(sheet.getByRole("region", { name: "Como vai ficar" })).toContainText("R$");
    // The whole sheet at once: where the scroll stops, the buttons that stay below cover part of a row.
    await page.setViewportSize({ width, height: 1600 });
    await expect(sheet.getByLabel("Título", { exact: true })).toBeVisible();
    await expect(sheet.getByRole("radio", { name: "Porcentagem (%)" })).toBeHidden();
    for (const name of ["Exemplos prontos", "Usar um cartão", "Funções", "Formato e tamanho"]) await sheet.getByText(name).click();
    await expect(sheet.getByRole("radio", { name: "Porcentagem (%)" })).toBeVisible();
    await expectAccessible(page, width);
    await sheet.getByRole("button", { name: "Pôr no painel" }).click();
    await expect(page.getByRole("region", { name: "Minha conta" })).toBeFocused();
    await page.getByRole("button", { name: "Pronto" }).click();
    await expect(page.getByRole("region", { name: "Minha conta" })).toContainText("R$");
  });
}

test("nothing of the formula is lost at 320px with large text", async ({ page }) => {
  await largeText(page);
  await edit(page);
  await page.getByRole("button", { name: "Pôr cartão" }).click();
  await page.getByRole("button", { name: /^Criar com fórmula/ }).click();
  await page.keyboard.type("s");
  await expect(page.getByRole("listbox", { name: "Sugestões" })).toBeVisible();
  await expectNothingLost(page);
  await page.keyboard.press("Escape");
  await page.getByText("Formato e tamanho").click();
  await expectNothingLost(page);
});

for (const width of [320, 360, 1280]) {
  test(`a card counts one category and what is pending at ${width}px, with no axe violations`, async ({ page }) => {
    if (width === 320) await largeText(page);
    else await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await edit(page);
    await page.getByRole("button", { name: "Ajustar Gastos", exact: true }).click();
    const sheet = page.getByRole("dialog", { name: "Ajustar cartão" });
    await sheet.getByLabel("Categoria").selectOption({ label: "Marketing e anúncios em portais de imóveis" });
    await sheet.getByRole("checkbox", { name: "Contar também o que está pendente" }).click();
    if (width === 320) await expectNothingLost(page);
    else await expectAccessible(page, width);
    await sheet.getByRole("button", { name: "Aplicar" }).click();
    await page.getByRole("button", { name: "Pronto" }).click();
    await expect(cardOf(page, "Gastos")).toContainText("efetivado e pendente · Marketing e anúncios");
    if (width === 320) await expectNothingLost(page);
    else await expectAccessible(page, width);
  });
}

test("a card stays in one chosen month, with no axe violations", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await edit(page);
  await page.getByRole("button", { name: "Ajustar Receitas", exact: true }).click();
  const sheet = page.getByRole("dialog", { name: "Ajustar cartão" });
  await sheet.getByLabel("Período").selectOption({ label: "Escolher o mês" });
  const month = await sheet.getByLabel("Qual mês").inputValue();
  expect(month).toMatch(/^\d{4}-\d{2}$/);
  await expectAccessible(page, 360);
  await sheet.getByRole("button", { name: "Aplicar" }).click();
  const reading = page.waitForRequest((request) => request.url().endsWith("/api/dashboard-numbers") && request.postData()?.includes(`"period":"${month}"`) === true);
  await page.getByRole("button", { name: "Pronto" }).click();
  await reading;
  await expect(page.getByText("Painel salvo.")).toBeVisible();
});

test("a card is saved as a spreadsheet", async ({ page }) => {
  await open(page);
  const saving = page.waitForEvent("download");
  await page.getByRole("button", { name: "Baixar em planilha: Gastos por categoria" }).click();
  expect((await saving).suggestedFilename()).toBe("imobflix-gastos-por-categoria.csv");
});

const oneCreditCard = [{ id: "11111111-1111-4111-8111-111111111111", ...creditCard }];

for (const width of [360, 1280]) {
  test(`the credit card is in the ready panel and is put again at ${width}px, with no axe violations`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await open(page, undefined, oneCreditCard);
    await expect(cardsOf(page)).toHaveCount(9);
    const invoice = cardOf(page, "Fatura do cartão");
    await expect(invoice).toContainText("Fecha em 05/12/2026");
    await expect(invoice.getByRole("link", { name: /^Ver faturas de Cartão Azul/ })).toHaveAttribute("href", /cartao=.+&fatura=2026-12-05$/);
    await expectAccessible(page, width);
    await page.getByRole("button", { name: "Editar painel" }).click();
    await page.getByRole("button", { name: "Pôr cartão" }).click();
    const sheet = page.getByRole("dialog", { name: "Pôr cartão" });
    await expect(sheet.getByRole("button", { name: /^Pôr ?: Limite disponível: Cartão Azul/ })).toBeAttached();
    await expectAccessible(page, width);
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Ajustar Fatura do cartão" }).click();
    await expect(page.getByRole("dialog", { name: "Ajustar cartão" }).getByLabel("Qual cartão de crédito")).toHaveValue(oneCreditCard[0].id);
    await expectAccessible(page, width);
  });
}

test("nothing of the credit card is lost at 320px with large text", async ({ page }) => {
  await largeText(page);
  await open(page, undefined, oneCreditCard);
  await expect(cardOf(page, "Fatura do cartão")).toContainText("Limite ultrapassado");
  await expectNothingLost(page, page.getByRole("link", { name: /^Ver faturas de Cartão Azul/ }));
  await expectNumbersInside(page);
});

const oneCard = (title: string): Panel["cards"] => [
  { id: "sales", kind: "numbers", title, width: 6, height: 4, chart: "number", source: "closed_deals", measures: ["count"], period: "this_month" },
];
const longName = "Vendas e captações do primeiro semestre da equipe do centro";
const three = () => [
  panelOf("a", { name: "Vendas", cards: oneCard("Negócios fechados") }),
  panelOf("b", { name: "Dinheiro", cards: oneCard("Fechados no mês") }),
  panelOf("c", { name: longName, cards: oneCard("Fechados da equipe") }),
];
const panelTitle = (page: Page, name: string) => page.getByRole("heading", { level: 1, name, exact: true });

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`a panel starts from a ready arrangement, takes a name and is erased at ${width}px ${colorScheme}, with no axe violations`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await open(page, undefined, undefined, three());
      await expectAccessible(page, width);

      await page.getByRole("button", { name: "Novo painel" }).click();
      const sheet = page.getByRole("dialog", { name: "Novo painel" });
      await expect(sheet.getByRole("button", { name: "Criar painel" })).toBeVisible();
      await expectAccessible(page, width);
      await sheet.getByRole("radio", { name: "Dinheiro do mês" }).click();
      await expect(sheet.getByLabel("Nome")).toHaveValue("Dinheiro do mês");
      await sheet.getByRole("button", { name: "Criar painel" }).click();
      await expect(panelTitle(page, "Dinheiro do mês")).toBeVisible();
      await expect(page).toHaveURL(/\/painel\?painel=painel-4$/);
      await expect(cardsOf(page)).toHaveCount(7);
      await expect(page.locator("main [tabindex='-1'][aria-busy]")).toBeFocused();

      await page.getByRole("button", { name: "Opções do painel" }).click();
      const options = page.getByRole("dialog", { name: "Opções do painel" });
      await expectAccessible(page, width);
      await options.getByLabel("Nome").fill("Caixa");
      await options.getByRole("button", { name: "Salvar" }).click();
      await expect(panelTitle(page, "Caixa")).toBeVisible();

      await page.getByRole("button", { name: "Opções do painel" }).click();
      await options.getByRole("button", { name: "Excluir painel" }).click();
      await expectAccessible(page, width);
      await page.getByRole("alertdialog", { name: "Excluir “Caixa”?" }).getByRole("button", { name: "Excluir", exact: true }).click();
      await expect(panelTitle(page, "Vendas")).toBeVisible();
      await expect(page.locator("main [tabindex='-1'][aria-busy]")).toBeFocused();
    });
  }
}

test("the panels are switched by keyboard, and the address and the way back keep which one is open", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await open(page, undefined, undefined, three());
  const links = page.getByRole("navigation", { name: "Meus painéis" });
  await expect(links.getByRole("link", { name: "Vendas", exact: true })).toHaveAttribute("aria-current", "page");
  await links.getByRole("link", { name: "Vendas", exact: true }).focus();
  await page.keyboard.press("Tab");
  await expect(links.getByRole("link", { name: "Dinheiro" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(panelTitle(page, "Dinheiro")).toBeVisible();
  await expect(page).toHaveURL(/\/painel\?painel=b$/);
  await page.reload();
  await expect(cardOf(page, "Fechados no mês")).toBeVisible();
  await page.goBack();
  await expect(cardOf(page, "Negócios fechados")).toBeVisible();

  await page.setViewportSize({ width: 360, height: 800 });
  await page.getByRole("combobox", { name: "Painel aberto" }).selectOption({ label: longName });
  await expect(cardOf(page, "Fechados da equipe")).toBeVisible();
  await expect(page).toHaveURL(/\?painel=c$/);
});

test("a change that was not saved stays when the browser goes back to another panel", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await open(page, undefined, undefined, three());
  await page.getByRole("link", { name: "Dinheiro" }).click();
  await expect(panelTitle(page, "Dinheiro")).toBeVisible();
  await page.getByRole("button", { name: "Editar painel" }).click();
  await page.getByRole("button", { name: "Tirar Fechados no mês" }).click();
  await page.goBack();
  await expect(page).toHaveURL(/\/painel$/);
  await expect(page.getByRole("heading", { name: "Editar painel" })).toBeVisible();
  await expect(panelTitle(page, "Dinheiro")).toBeVisible();
  await page.getByRole("button", { name: "Pronto" }).click();
  await expect(page.getByText("Painel salvo.")).toBeVisible();
  await expect(panelTitle(page, "Dinheiro")).toBeVisible();
  await expect(page.getByText("O painel está vazio.")).toBeVisible();
});

test("the panel that was chosen opens first in this browser", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await open(page, undefined, undefined, three());
  await page.getByRole("link", { name: "Dinheiro" }).click();
  await expect(panelTitle(page, "Dinheiro")).toBeVisible();
  await page.getByRole("button", { name: "Opções do painel" }).click();
  await page.getByRole("checkbox", { name: "Abrir este painel primeiro" }).click();
  await page.getByRole("button", { name: "Salvar" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.goto("/painel");
  await expect(panelTitle(page, "Dinheiro")).toBeVisible();
});

test("nothing of the panels is lost at 320px with large text", async ({ page }) => {
  await largeText(page);
  await open(page, undefined, undefined, three());
  await page.getByRole("combobox", { name: "Painel aberto" }).selectOption({ label: longName });
  await expect(cardOf(page, "Fechados da equipe")).toBeVisible();
  await expectNothingLost(page, page.getByRole("button", { name: "Novo painel" }));
  await page.getByRole("button", { name: "Novo painel" }).click();
  const sheet = page.getByRole("dialog", { name: "Novo painel" });
  await expect(sheet.getByRole("button", { name: "Criar painel" })).toBeAttached();
  await expectNothingLost(page, sheet.getByRole("button", { name: "Criar painel" }));
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Opções do painel" }).click();
  await expect(page.getByRole("dialog", { name: "Opções do painel" })).toBeVisible();
  await expectNothingLost(page, page.getByRole("button", { name: "Salvar" }));
  await page.getByRole("button", { name: "Excluir painel" }).click();
  await expect(page.getByRole("alertdialog")).toBeVisible();
  await expectNothingLost(page, page.getByRole("button", { name: "Excluir", exact: true }));
});
