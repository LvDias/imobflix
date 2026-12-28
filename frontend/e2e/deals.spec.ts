import type { Page } from "@playwright/test";
import { businessDate } from "../components/shared/business-date";
import type { components } from "../lib/api/schema";
import { dealCounts } from "./deal-counts";
import { expectAccessible } from "./axe";
import { expectNothingLost, largeText } from "./large-text";
import { asAgency, expect, owner, test } from "./test";

type Schemas = components["schemas"];
type Deal = Schemas["DealCardDto"];

const id = (kind: string, index: number) => `0193e0a0-0000-7000-8000-${kind}${String(index).padStart(11, "0")}`;
const ana = { id: id("a", 1), name: "Ana Exemplo" };
const caio = { id: id("a", 2), name: "Caio Exemplo de Nome Bastante Comprido" };
const stages: Schemas["StageDto"][] = [
  { id: id("f", 1), kind: "new", name: "Novo" },
  { id: id("f", 2), kind: "open", name: "Em contato" },
  { id: id("f", 3), kind: "open", name: "Visita" },
  { id: id("f", 4), kind: "open", name: "Proposta" },
  { id: id("f", 5), kind: "documentation", name: "Documentação" },
  { id: id("f", 6), kind: "closed", name: "Fechado" },
  { id: id("f", 7), kind: "lost", name: "Perdido" },
];
const labels = (["blue", "mustard", "gray", "pink"] as const).map((color, index) => ({
  id: id("e", index),
  color,
  name: ["Minha Casa Minha Vida", "Urgente", "Investidor", "Retorno"][index] ?? "",
}));

const deal = (index: number, stage: number, more: Partial<Deal> = {}): Deal => ({
  id: id("d", index),
  version: 1,
  stage_id: stages[stage]?.id ?? "",
  customer: { contact_id: id("c", index), name: `Cliente Inventado ${index}` },
  property_title: "Apartamento Exemplo no Residencial Inventado das Palmeiras, torre 2",
  value_cents: 35_000_000 + index,
  labels: [],
  assignees: [ana],
  checklist: { done: 0, total: 0 },
  next_action: null,
  due_on: null,
  is_late: false,
  has_removed_floor_plan: false,
  possible_duplicate: false,
  stopped_days: null,
  updated_at: "2026-12-20T15:00:00Z",
  ...more,
});

const firstDeals = () => [
  deal(1, 0, {
    is_late: true,
    stopped_days: 9,
    possible_duplicate: true,
    value_cents: 35_000_000,
    labels,
    checklist: { done: 3, total: 7 },
    assignees: [ana, caio],
    due_on: businessDate(-1),
    next_action: { id: id("9", 1), action: "Ligar para confirmar a visita", due_on: businessDate(-1), due_time: "14:30" },
  }),
  deal(2, 0, { stopped_days: 8, property_title: null, value_cents: null, assignees: [] }),
  ...Array.from({ length: 40 }, (_, index) => deal(index + 3, 0)),
  deal(50, 1),
  deal(51, 1),
  deal(52, 1),
  deal(60, 5),
  deal(70, 6),
];

async function serve(page: Page, initial = firstDeals()) {
  let deals = initial;
  const places: Schemas["PlaceDealBody"][] = [];
  const inStage = (stage: string) => deals.filter(({ stage_id }) => stage_id === stage);
  const answers = { place: 200 };
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname.replace("/api/", "");
    const query = url.searchParams;
    if (path === "me") return route.fallback();
    if (path === "stages") return route.fulfill({ json: { data: stages } });
    if (path === "labels") return route.fulfill({ json: { data: labels.map((label) => ({ ...label, contacts: 0, deals: 1 })) } });
    if (path === "members") {
      const members = [caio, ana].map((member) => ({ ...member, email: null, role: "broker", finance_granted: false, is_current_user: member === ana }));
      return route.fulfill({ json: { data: members, meta: { page: 1, per_page: 100, total: 2 } } });
    }
    if (path === "contacts/matches") return route.fulfill({ json: { data: [] } });
    if (path === "deals/board") {
      const customer = query.get("customer");
      const data = stages.map((stage) => {
        const rows = inStage(stage.id).filter(({ customer: { name } }) => !customer || name.includes(customer));
        return { stage, total: rows.length, deals: rows.slice(0, 30) };
      });
      return route.fulfill({ json: { data } });
    }
    if (path === "deals" && request.method() === "POST") {
      const body = request.postDataJSON() as Schemas["CreateDealBody"];
      const created = { ...deal(99, 0), stage_id: body.stage_id ?? stages[0]?.id ?? "", customer: { contact_id: id("c", 99), name: body.name ?? "" } };
      deals = [created, ...deals];
      return route.fulfill({ status: 201, json: { data: created } });
    }
    if (path === "deals") {
      const rows = query.get("stage_id") ? inStage(query.get("stage_id") ?? "") : deals;
      const [current, per_page] = [Number(query.get("page") ?? 1), Number(query.get("per_page") ?? 20)];
      return route.fulfill({
        json: { data: rows.slice((current - 1) * per_page, current * per_page), meta: { page: current, per_page, total: rows.length }, counts: dealCounts(rows) },
      });
    }
    if (path.endsWith("/place")) {
      const body = request.postDataJSON() as Schemas["PlaceDealBody"];
      places.push(body);
      if (answers.place !== 200) {
        return route.fulfill({ status: answers.place, json: { error: { code: "conflict", message: "Mudou", field: null } } });
      }
      const moved = deals.find((card) => path.includes(card.id));
      if (!moved) return route.fulfill({ status: 404, json: {} });
      const next = { ...moved, stage_id: body.stage_id, version: moved.version + 1 };
      const others = deals.filter((card) => card !== moved);
      const above = others.findIndex((card) => card.id === body.after_deal_id);
      deals = body.place === "last" ? [...others, next] : others.toSpliced(above + 1, 0, next);
      return route.fulfill({ json: { data: next } });
    }
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado", field: null } } });
  });
  return { places, answers };
}

async function withoutClosing(page: Page) {
  const permissions = ["customer:read", "customer:write"];
  await page.route("**/api/me", (route) =>
    route.fulfill({ json: { data: { ...owner, workspace: { ...owner.workspace, permissions } } } }),
  );
}

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

const stage = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const card = (page: Page, index: number) => page.locator(`[data-deal="${id("d", index)}"]`).filter({ visible: true });
const handle = (page: Page, index: number) =>
  page.getByRole("button", { name: `Arrastar negócio de Cliente Inventado ${index}`, exact: true });
const mover = (page: Page, index: number) =>
  page.getByRole("button", { name: `Mover negócio de Cliente Inventado ${index}`, exact: true });

async function middle(page: Page, index: number) {
  const box = await card(page, index).boundingBox();
  if (!box) throw new Error("no card");
  return { x: box.x + box.width / 2, y: box.y + 20, height: box.height, top: box.y };
}

for (const [width, isLarge] of [[320, false], [320, true], [360, false], [1280, false]] as const) {
  const at = `${width}px ${isLarge ? "with the text at 200%" : "with the common text"}`;

  test(`a deal says that the time of its visit of today has passed, and is not late, at ${at}`, async ({ page }) => {
    if (isLarge) await largeText(page);
    await page.clock.setFixedTime(new Date("2026-12-22T15:00:00Z"));
    const visit = { id: id("9", 1), action: "Visita", due_on: "2026-12-22", due_time: "10:00:00" };
    await serve(page, [deal(1, 0, { next_action: visit }), deal(70, 6, { next_action: visit })]);
    for (const path of ["/negocios", "/negocios?ver=lista"]) {
      await open(page, path, width);
      await expect(card(page, 1).or(page.getByRole("row").filter({ hasText: "Cliente Inventado 1" })).first()).toContainText("VisitaHoje às 10:00 · Passou da hora");
      await expect(page.getByText("Passou da hora").filter({ visible: true })).toHaveCount(1);
      await expect(page.getByText("Atrasado")).toHaveCount(0);
      await (isLarge ? expectNothingLost(page) : expectAccessible(page, width));
    }
  });

  test(`a new deal asks whether the customer buys or sells, at ${at}`, async ({ page }) => {
    if (isLarge) await largeText(page);
    await serve(page, []);
    await open(page, "/negocios?novo=1", width);
    const sheet = page.getByRole("dialog", { name: "Novo negócio" });
    await sheet.getByRole("button", { name: "Cadastrar novo cliente" }).click();
    await sheet.getByLabel("Nome", { exact: true }).fill("Bia Inventada");
    await sheet.getByLabel("WhatsApp", { exact: true }).fill("62999990000");
    await expect(sheet.getByRole("radio", { checked: true })).toHaveCount(0);
    const save = sheet.getByRole("button", { name: "Salvar" });
    await save.click();
    const wants = sheet.getByRole("radiogroup", { name: "O cliente quer" });
    await expect(wants).toHaveAccessibleDescription("Escolha uma opção.");
    await expect(sheet.getByRole("radio", { name: "Comprar" })).toBeFocused();
    await (isLarge ? expectNothingLost(page, save) : expectAccessible(page, width));
    await sheet.getByRole("radio", { name: "Comprar" }).press("ArrowDown");
    await expect(sheet.getByRole("radio", { name: "Vender" })).toBeChecked();
    const sent = page.waitForRequest((request) => request.method() === "POST" && request.url().endsWith("/api/deals"));
    await save.click();
    expect((await sent).postDataJSON()).toMatchObject({ name: "Bia Inventada", intent: "sell" });
    await expect(page.getByText("Negócio criado.")).toBeVisible();
  });
}

const rentStages: Schemas["StageDto"][] = (
  [
    ["new", "Novo"],
    ["open", "Análise cadastral"],
    ["documentation", "Contrato"],
    ["closed", "Alugado"],
    ["lost", "Perdido"],
  ] as const
).map(([kind, name], index) => ({ id: id("b", index), kind, name, funnel: "rent" }));

async function serveRentals(page: Page) {
  await serve(page);
  await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, rent_funnel_enabled: true } } }));
  await page.route("**/api/stages", (route) => route.fulfill({ json: { data: [...stages, ...rentStages] } }));
  await page.route("**/api/deals/board?*funnel=rent*", (route) => {
    const rental = { ...deal(80, 0), stage_id: rentStages[0]!.id, funnel: "rent" as const, value_cents: 200_000 };
    const data = rentStages.map((stage, index) => ({ stage, total: index ? 0 : 1, deals: index ? [] : [rental] }));
    return route.fulfill({ json: { data } });
  });
}

for (const [width, isLarge] of [[320, true], [360, false], [1280, false]] as const) {
  test(`the rentals have a board of their own at ${width}px ${isLarge ? "with the text at 200%" : "with the common text"}`, async ({ page }) => {
    if (isLarge) await largeText(page);
    const check = () => (isLarge ? expectNothingLost(page) : expectAccessible(page, width));
    await serveRentals(page);
    await open(page, "/negocios", width);
    const funnel = page.getByRole("navigation", { name: "Funil", exact: true });
    await expect(funnel.getByRole("link", { name: "Vendas" })).toHaveAttribute("aria-current", "true");
    await expect(card(page, 1)).toBeVisible();
    await check();
    await funnel.getByRole("link", { name: "Aluguel" }).click();
    await expect(page).toHaveURL("/negocios?funil=aluguel");
    await expect(card(page, 80)).toBeVisible();
    await expect(stage(page, "Contrato")).toBeAttached();
    await expect(stage(page, "Documentação")).toHaveCount(0);
    await check();
    await page.getByRole("button", { name: "Novo negócio" }).click();
    const sheet = page.getByRole("dialog", { name: "Novo negócio" });
    await sheet.getByRole("button", { name: "Cadastrar novo cliente" }).click();
    await expect(sheet.getByRole("radio", { name: "Colocar para alugar" })).toBeVisible();
    await expect(sheet.getByLabel("Aluguel por mês em reais (opcional)")).toBeVisible();
    await check();
  });
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the board has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await open(page, "/negocios", width, colorScheme);
      await expect(card(page, 1)).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Adicionar negócio em Novo" }).click();
      await expect(page.getByLabel("Nome")).toBeFocused();
      await expectAccessible(page, width);
      await page.getByLabel("Nome").press("Escape");
      await mover(page, 1).click();
      await expect(page.getByRole("dialog")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`the list and its sheets have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await open(page, "/negocios?ver=lista&responsavel=eu", width, colorScheme);
      await expect(card(page, 1)).toBeVisible();
      await expectAccessible(page, width);
      if (width === 360) {
        await page.getByRole("button", { name: "Filtros (1)" }).click();
        await expect(page.getByRole("dialog", { name: "Filtros" })).toBeVisible();
        await expectAccessible(page, width);
        await page.getByRole("button", { name: "Ver resultados" }).click();
      }
      await page.getByRole("button", { name: "Novo negócio" }).click();
      await expect(page.getByRole("dialog", { name: "Novo negócio" })).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`empty and failed boards have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page, []);
      await open(page, "/negocios", width, colorScheme);
      await expect(page.getByText("Nenhum negócio ainda")).toBeVisible();
      await expectAccessible(page, width);
      await page.goto("/negocios?busca=Zeca");
      await expect(page.getByText("Nada encontrado com estes filtros")).toBeVisible();
      await expectAccessible(page, width);
      await page.route("**/api/deals/board*", (route) => route.fulfill({ status: 404, json: {} }));
      await page.goto("/negocios");
      await expect(page.getByText("Não foi possível carregar seus negócios.")).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

test("a card is dragged by mouse to the middle of another column, and a click still opens it", async ({ page }) => {
  const { places } = await serve(page);
  await open(page, "/negocios", 1280);
  const from = await middle(page, 1);
  const above = await middle(page, 50);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 4, from.y);
  await expect(page.locator("[data-gap]")).toHaveCount(0);
  await page.mouse.move(above.x, above.top + above.height * 0.8, { steps: 8 });
  await expect(stage(page, "Em contato").locator("[data-gap]")).toBeVisible();
  await page.mouse.up();
  await expect(stage(page, "Em contato").getByRole("link", { name: /Cliente/ })).toHaveText([/50$/, /Inventado 1$/, /51$/, /52$/]);
  await expect.poll(() => places).toEqual([{ version: 1, stage_id: stages[1]?.id, place: "after", after_deal_id: id("d", 50) }]);
  await expect(page).toHaveURL("/negocios");
  await expect(handle(page, 1)).toBeFocused();
  await page.getByRole("link", { name: "Cliente Inventado 1", exact: true }).click();
  await expect(page).toHaveURL(`/negocios/${id("d", 1)}`);
});

// The board scrolls a step in each frame, and WebKit without a graphics card draws less than ten in a second.
const scrolled = 30_000;

test("the drag scrolls near the edge, Esc gives up, and Fechado takes no card without deal:close", async ({ page }) => {
  test.slow();
  const { places } = await serve(page);
  await withoutClosing(page);
  await open(page, "/negocios", 1280);
  const from = await middle(page, 1);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(1270, from.y, { steps: 5 });
  await expect(page.getByRole("heading", { name: "Perdido" })).toBeInViewport({ ratio: 1, timeout: scrolled });
  await page.keyboard.press("Escape");
  await expect(page.getByText(/Movimento cancelado/)).toBeAttached();
  await page.mouse.up();
  await expect(page).toHaveURL("/negocios");

  await page.getByRole("heading", { name: "Novo" }).scrollIntoViewIfNeeded();
  await handle(page, 50).scrollIntoViewIfNeeded();
  const again = await middle(page, 50);
  await page.mouse.move(again.x, again.y);
  await page.mouse.down();
  await page.mouse.move(1270, again.y, { steps: 5 });
  await expect
    .poll(
      () =>
        stage(page, "Fechado").evaluate((column) => {
          const area = column.closest(".overflow-x-auto");
          return area && area.scrollWidth - area.clientWidth - area.scrollLeft;
        }),
      { timeout: scrolled },
    )
    .toBeLessThan(2);
  const closed = await stage(page, "Fechado").boundingBox();
  await page.mouse.move((closed?.x ?? 0) + 100, (closed?.y ?? 0) + 60, { steps: 5 });
  await expect(page.getByText("Não aceita este cartão.", { exact: true })).toBeVisible();
  await page.mouse.up();
  await expect(page.getByText("Só quem cuida do fechamento pode fechar negócios. Peça ao titular da conta.")).toBeVisible();
  expect(places).toEqual([]);
});

test("on a touch screen the card moves only after a long press", async ({ browser, browserName, baseURL }) => {
  test.skip(browserName !== "chromium", "only Chromium lets a test touch, hold and drag");
  const context = await browser.newContext({ baseURL, hasTouch: true, viewport: { width: 820, height: 800 } });
  const page = await context.newPage();
  await page.route("**/api/me", async (route) => {
    const { owner } = await import("./test");
    return route.fulfill({ json: { data: owner } });
  });
  const { places } = await serve(page);
  await page.goto("/negocios");
  await expect(card(page, 1)).toBeVisible();
  const from = await middle(page, 1);
  const to = await middle(page, 50);
  const client = await context.newCDPSession(page);
  const touch = (type: "touchStart" | "touchMove" | "touchEnd", x?: number, y?: number) =>
    client.send("Input.dispatchTouchEvent", { type, touchPoints: x === undefined || y === undefined ? [] : [{ x, y }] });

  await touch("touchStart", from.x, from.y + 60);
  for (const step of [10, 20, 40, 60]) await touch("touchMove", from.x, from.y + 60 - step);
  await touch("touchEnd");
  await expect(page.locator("[data-gap]")).toHaveCount(0);
  expect(places).toEqual([]);

  await page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        let last = -1;
        const wait = () => {
          if (window.scrollY === last) return resolve();
          last = window.scrollY;
          setTimeout(wait, 150);
        };
        wait();
      }),
  );
  await page.evaluate(() => window.scrollTo(0, 0));
  const start = await middle(page, 1);
  await touch("touchStart", start.x, start.y);
  await expect(page.getByText(/Inventado 1 selecionado/)).toBeAttached();
  for (const share of [0.3, 0.6, 1]) await touch("touchMove", start.x + (to.x - start.x) * share, start.y);
  await expect(stage(page, "Em contato").locator("[data-gap]")).toBeVisible();
  await touch("touchEnd");
  await expect(stage(page, "Em contato").getByRole("link", { name: "Cliente Inventado 1", exact: true })).toBeVisible();
  await expect(page).toHaveURL("/negocios");
  await context.close();
});

test("a card goes to another column by keyboard and brings the focus", async ({ page }) => {
  const { places, answers } = await serve(page);
  await open(page, "/negocios", 1280);
  await handle(page, 2).focus();
  await page.keyboard.press("Space");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowDown");
  await expect(page.getByText("Posição 2 de 4.")).toBeAttached();
  await expect(stage(page, "Em contato").locator("[data-gap]")).toBeInViewport();
  const refreshedAfterSaving = page.waitForResponse(/\/api\/deals\/board/);
  await page.keyboard.press("Space");
  await expect(handle(page, 2)).toBeFocused();
  await expect(stage(page, "Em contato").getByRole("link", { name: /Cliente/ })).toHaveCount(4);
  await expect.poll(() => places).toHaveLength(1);
  await refreshedAfterSaving;

  answers.place = 409;
  await page.keyboard.press("Space");
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("Space");
  await expect(page.getByText(/mudou em outro lugar/)).toBeVisible();
  await expect(stage(page, "Em contato").getByRole("link", { name: "Cliente Inventado 2", exact: true })).toBeVisible();
  await expect(handle(page, 2)).toBeFocused();
});

test("at 360px the sheet moves the card, and Etapa follows the column shown", async ({ page }) => {
  await serve(page);
  await withoutClosing(page);
  await open(page, "/negocios", 360);
  await expect(handle(page, 1)).toHaveCount(0);
  const jump = page.getByRole("combobox", { name: "Etapa" });
  await expect(jump.locator("option:checked")).toHaveText("Novo (42)");
  await mover(page, 1).click();
  const sheet = page.getByRole("dialog", { name: "Mover negócio de Cliente Inventado 1" });
  await expect(sheet.getByRole("radio", { name: "Fechado" })).toHaveCount(0);
  await sheet.getByRole("radio", { name: "Proposta" }).check();
  await sheet.getByRole("button", { name: "Mover" }).press("Enter");
  await expect(sheet).toBeHidden();
  await expect(mover(page, 1)).toBeFocused();
  await expect(card(page, 1)).toBeInViewport();
  await expect(jump.locator("option:checked")).toHaveText("Proposta (1)");
  await jump.selectOption({ label: "Perdido (1)" });
  await expect(page.getByRole("heading", { name: "Perdido" })).toBeInViewport({ ratio: 1 });
  await expect(jump.locator("option:checked")).toHaveText("Perdido (1)");
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(360);
});

test("columns are skipped by keyboard, load more, and quick creation enters at the top", async ({ page }) => {
  await serve(page);
  await open(page, "/negocios", 1280);
  await page.getByRole("link", { name: "Pular para Em contato" }).press("Enter");
  await expect(page.getByRole("heading", { name: "Em contato" })).toBeFocused();
  await page.getByRole("button", { name: "Carregar mais" }).press("Enter");
  await expect(card(page, 31)).toBeFocused();
  await expect(card(page, 31)).toBeInViewport();
  await page.getByRole("button", { name: "Adicionar negócio em Visita" }).click();
  await page.keyboard.type("Bia Inventada");
  await page.getByLabel("WhatsApp").fill("62999990000");
  await page.keyboard.press("Enter");
  await expect(stage(page, "Visita").getByRole("link", { name: "Bia Inventada" })).toBeVisible();
  await expect(page.getByLabel("Nome")).toBeFocused();
});

test("changes of other people arrive when the window gets the focus back", async ({ page }) => {
  await serve(page);
  await open(page, "/negocios", 1280);
  await expect(card(page, 51)).toBeVisible();
  await page.route("**/api/deals/board*", (route) =>
    route.fulfill({ json: { data: stages.map((item) => ({ stage: item, total: 0, deals: [] })) } }),
  );
  await page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")));
  await expect(card(page, 51)).toHaveCount(0);
});

test("filters stay in the address and when the view changes", async ({ page }) => {
  await serve(page);
  await open(page, "/negocios", 1280);
  await page.getByLabel("Buscar por cliente").fill("Inventado 5");
  await expect(page).toHaveURL("/negocios?busca=Inventado+5");
  await expect(page.getByText("4 negócios encontrados.")).toBeAttached();
  await page.getByRole("link", { name: "Lista" }).click();
  await expect(page).toHaveURL("/negocios?ver=lista&busca=Inventado+5");
  await page.getByLabel("Ordenar por").selectOption("Maior valor");
  await expect(page).toHaveURL(/ordem=maior-valor/);
  await page.getByRole("button", { name: "Próxima" }).press("Enter");
  await expect(page).toHaveURL(/pagina=2/);
  await page.getByLabel("Etapa").selectOption("Novo");
  await expect(page).not.toHaveURL(/pagina/);
});

test("at 1024px the filters are wide enough to read the choice", async ({ page }) => {
  await serve(page);
  await open(page, "/negocios?ver=lista", 1024);
  await expect(card(page, 1)).toBeVisible();
  for (const name of ["Responsável", "Etiqueta", "Origem", "Etapa"]) {
    const box = await page.getByLabel(name, { exact: true }).boundingBox();
    expect(box?.width).toBeGreaterThanOrEqual(96);
  }
  await expectAccessible(page, 1024);
});

test("a column that refuses the card comes whole into view and says so, by keyboard and by mouse", async ({ page }) => {
  await serve(page);
  await withoutClosing(page);
  await open(page, "/negocios", 1280);
  const refusal = page.getByText("Não aceita este cartão.", { exact: true });
  await handle(page, 50).focus();
  await page.keyboard.press("Space");
  for (let step = 0; step < 4; step += 1) await page.keyboard.press("ArrowRight");
  await expect(stage(page, "Fechado")).toBeInViewport({ ratio: 1 });
  await expect(refusal).toBeInViewport({ ratio: 1 });
  await page.keyboard.press("Escape");
  await expect(refusal).toHaveCount(0);

  await handle(page, 50).scrollIntoViewIfNeeded();
  const from = await middle(page, 50);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(1270, from.y, { steps: 5 });
  await expect(page.getByRole("heading", { name: "Fechado" })).toBeInViewport({ ratio: 1, timeout: scrolled });
  const closed = await stage(page, "Fechado").boundingBox();
  await page.mouse.move((closed?.x ?? 0) + 100, (closed?.y ?? 0) + 60, { steps: 5 });
  await expect(refusal).toBeVisible();
  await page.mouse.up();
});

test("Mover stays in view in the table at 1280px, and the initials tell the names", async ({ page }) => {
  await serve(page);
  await open(page, "/negocios?ver=lista", 1280);
  await expect(mover(page, 1)).toBeInViewport({ ratio: 1 });
  await page.goto("/negocios");
  const names = card(page, 1).getByTitle(`${ana.name}, ${caio.name}`);
  await names.hover();
  await expect(names).toBeVisible();
});

for (const [who, width] of [["alone", 1280], ["alone", 1440], ["in a team", 1440]] as const) {
  test(`the table of who works ${who} does not scroll to the side at ${width}px`, async ({ page }) => {
    const deals = firstDeals();
    const mine = [{ id: owner.id, name: owner.name }];
    await serve(page, who === "alone" ? deals.map((each) => ({ ...each, assignees: mine })) : deals);
    await open(page, "/negocios?ver=lista", width);
    await expect(card(page, 1)).toBeVisible();
    await expect(page.getByRole("columnheader", { name: "Responsáveis" })).toHaveCount(who === "alone" ? 0 : 1);
    await expect(page.getByRole("columnheader", { name: "Última mudança" })).toBeHidden();
    await expect(page.getByLabel("Ordenar por")).toHaveValue("last_change");
    const extra = await page.locator("[data-slot=table-container]").evaluate((box) => box.scrollWidth - box.clientWidth);
    expect(extra).toBeLessThanOrEqual(0);
  });
}

test("at 360px the result is announced only after the filters close", async ({ page }) => {
  await serve(page);
  await open(page, "/negocios", 360);
  await page.getByRole("button", { name: "Filtros" }).click();
  const sheet = page.getByRole("dialog", { name: "Filtros" });
  const answered = page.waitForResponse(/deals\/board\?.*assignee/);
  await sheet.getByLabel("Responsável").selectOption("Eu");
  await answered;
  const result = page.getByText("47 negócios encontrados.");
  await page.waitForTimeout(500);
  await expect(result).toHaveCount(0);
  await sheet.getByRole("button", { name: "Ver resultados" }).press("Enter");
  await expect(sheet).toBeHidden();
  await expect(result).toBeAttached();
});

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`in an agency, quick creation asks who brought the customer at ${width} px, ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await asAgency(page);
      await open(page, "/negocios", width, colorScheme);
      await page.getByRole("button", { name: "Adicionar negócio em Novo" }).click();
      const column = stage(page, "Novo");
      await column.getByLabel("Nome").fill("Dora Nova");
      await column.getByLabel("WhatsApp").fill("62999990001");
      await column.getByRole("button", { name: "Adicionar", exact: true }).click();
      await expect(column.getByText("Diga quem trouxe este cliente.")).toBeVisible();
      await expect(column.getByRole("radio", { name: "Eu trouxe" })).toBeFocused();
      await expectAccessible(page, width);
      await column.getByRole("radio", { name: "A imobiliária" }).click();
      const sent = page.waitForRequest((request) => request.method() === "POST" && request.url().endsWith("/api/deals"));
      await column.getByRole("button", { name: "Adicionar", exact: true }).click();
      expect((await sent).postDataJSON()).toMatchObject({ name: "Dora Nova", ownership: "agency" });
    });
  }
}

for (const height of [800, 600]) {
  test(`an open quick creation leaves the cards of the column within reach at 1280x${height}`, async ({ page }) => {
    await serve(page);
    await asAgency(page);
    const match = { id: id("c", 90), name: "Dora Nova", whatsapp: "+5562999990001", email: null, reasons: ["whatsapp"] };
    await page.route("**/api/contacts/matches", (route) => route.fulfill({ json: { data: [match] } }));
    await open(page, "/negocios", 1280);
    await page.setViewportSize({ width: 1280, height });
    const cards = (name: string) => stage(page, name).locator("ul:has(> [data-deal])");
    await expect(card(page, 60)).toBeVisible();
    const [list, only] = [await cards("Fechado").boundingBox(), await card(page, 60).boundingBox()];
    expect(Math.round((list?.height ?? 0) - (only?.height ?? 0))).toBeLessThanOrEqual(4);

    await page.getByRole("button", { name: "Adicionar negócio em Novo" }).click();
    const novo = stage(page, "Novo");
    await novo.getByLabel("Nome").fill("Dora Nova");
    await novo.getByLabel("WhatsApp").fill("62999990001");
    await novo.getByRole("radio", { name: "Eu trouxe" }).click();
    await novo.getByRole("button", { name: "Adicionar", exact: true }).click();
    await expect(novo.getByText("Esta pessoa já está cadastrada?")).toBeVisible();
    expect((await cards("Novo").boundingBox())?.height).toBeGreaterThanOrEqual(160);
    for (const target of [
      novo.getByRole("button", { name: "Carregar mais" }),
      card(page, 1).getByRole("link"),
      novo.getByRole("button", { name: "É outra pessoa: cadastrar mesmo assim" }),
    ]) {
      await target.focus();
      await expect(target).toBeInViewport({ ratio: 1 });
      const [inside, outside] = [await target.boundingBox(), await novo.boundingBox()];
      if (!inside || !outside) throw new Error("not on the page");
      expect(inside.y).toBeGreaterThanOrEqual(outside.y);
      expect(inside.y + inside.height).toBeLessThanOrEqual(outside.y + outside.height);
    }
  });
}
