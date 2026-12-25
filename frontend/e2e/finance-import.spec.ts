import type { Page } from "@playwright/test";
import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expectInReach, expectNothingLost, largeText } from "./large-text";
import { expect, owner, test } from "./test";

// A trace of what falls: the artifact of the CI says in which call it stopped.
test.use({ trace: "retain-on-failure" });

type Schemas = components["schemas"];
type Line = Schemas["StatementLineDto"];

const path = "/financeiro/importar";
const most = 99_999_999_999;
const id = (number: number) => `0193e0a0-0000-7000-8000-${String(number).padStart(12, "0")}`;
const [bank, sales, marketing, importId] = [1, 2, 3, 90].map(id);
const longName = "Banco com um nome bastante comprido para caber";
const longText = "PIX RECEBIDO DE PESSOA EXEMPLO COM UM NOME BASTANTE COMPRIDO 00000000000000000000000000000000000000";

const catalog: Schemas["CatalogDto"] = {
  accounts: [{ id: bank, name: longName, version: 1 }],
  cards: [],
  categories: [
    { id: sales, name: "Vendas diretas de imóveis na planta", group: "income", version: 1 },
    { id: marketing, name: "Marketing", group: "expense", version: 1 },
  ],
  subcategories: [],
  ids_with_entries: [],
};

const line = (number: number, more: Partial<Line> = {}): Line => ({
  number,
  date: "2026-12-10",
  description: `Linha ${number}`,
  amount: most,
  direction: number % 2 ? "in" : "out",
  situation: "new",
  ...more,
});
const lines = [
  line(1, { description: longText }),
  line(2),
  line(3, {
    situation: "similar",
    similar: { id: "e", date: "2026-12-09", description: longText, amount: most, kind: "other", status: "pending", can_settle: false },
  }),
  line(4, { situation: "already_imported", date: "2026-12-01" }),
  line(5, { situation: "error", date: null, amount: null, direction: null, reason: "Data inválida: 31/02/2026" }),
  line(6, { description: `<img src=x onerror="document.title='injected'">` }),
];

const cell = (text: string, more: Partial<Schemas["CsvCellDto"]> = {}) => ({ text, ...more });
const columns: Schemas["StatementColumnsDto"] = {
  rows: [
    [cell("Data"), cell("Histórico do lançamento"), cell("Valor"), cell("Saldo depois do lançamento")],
    ...Array.from({ length: 4 }, () => [
      cell("22/12/2026", { date: "2026-12-22" }),
      cell(longText),
      cell("999.999.999,99", { amount: most }),
      cell("999.999.999,99", { amount: most }),
    ]),
  ],
  suggestion: { has_header: true, date_column: 0, description_column: 1, amount_column: 2 },
};

async function visit(
  page: Page,
  { search = "", width = 1280, height = 800, colorScheme = "light" as "light" | "dark", shown = lines } = {},
) {
  const preview = (format: "ofx" | "csv") => ({
    id: importId,
    format,
    account: { id: bank, name: longName },
    expires_at: "2026-12-24T12:00:00Z",
    lines: shown,
  });
  await page.route("**/api/finance/books/*/catalog", (route) => route.fulfill({ json: { data: catalog } }));
  await page.route(/\/statement-imports(\/.*)?(\?.*)?$/, (route) => {
    const request = route.request();
    const { pathname, searchParams } = new URL(request.url());
    if (pathname.endsWith("/confirmation")) {
      const chosen: Schemas["ChosenLineBody"][] = request.postDataJSON().lines;
      const { length } = chosen;
      const settled = chosen.filter((sent) => sent.settles_entry_id ?? sent.settles_with_other_amount).length;
      const other_amounts = chosen.flatMap(({ settles_with_other_amount: seen }) => (seen ? [{ ...seen, description: longText, amount: most }] : []));
      return route.fulfill({ json: { data: { entries: length - settled, settled_entries: settled, newest_on: "2026-12-10", other_amounts } } });
    }
    if (request.method() === "GET") return route.fulfill({ json: { data: { ...preview("csv"), id: pathname.split("/").at(-1) } } });
    if (request.postData()?.startsWith("Data") && !searchParams.has("date_column")) {
      return route.fulfill({ json: { data: { columns } } });
    }
    return route.fulfill({
      status: 201,
      json: { data: { import: preview(searchParams.has("date_column") ? "csv" : "ofx") } },
    });
  });
  await page.setViewportSize({ width, height });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(`${path}?livro=empresa${search}`);
  await expect(page.locator("h1", { hasText: "Importar extrato" })).toBeVisible();
  await expect(page).toHaveTitle(`Importar extrato · Financeiro · ${brandName}`);
}

const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name, exact: true });
const step = (page: Page, name: string) => page.getByRole("heading", { level: 2, name });
const attach = async (page: Page, name: string, text: string) => {
  const choosing = page.waitForEvent("filechooser");
  await button(page, "Escolher arquivo").click();
  await (await choosing).setFiles({ name, mimeType: "", buffer: Buffer.from(text) });
};
const inPreview = `&importacao=${importId}`;

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`every step has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      const check = () => expectAccessible(page, width);
      await visit(page, { width, colorScheme });
      await button(page, "Continuar").click();
      await expect(page.getByText("Escolha um arquivo.")).toBeVisible();
      await check();
      await attach(page, "extrato.csv", "Data;Histórico;Valor\n");
      await button(page, "Continuar").click();

      await expect(step(page, "Diga o que há em cada coluna")).toBeFocused();
      await expect(page.getByText(/^22\/12\/2026 · PIX/)).toBeVisible();
      await check();
      await button(page, "Continuar").click();

      await expect(step(page, "Confira o que vai entrar")).toBeFocused();
      await button(page, "Importar 3 lançamentos").click();
      await expect(page.getByText(/Falta a categoria de 3 linhas/)).toBeVisible();
      await check();
      await button(page, "Definir categoria").click();
      const sheet = page.getByRole("dialog", { name: "Definir categoria" });
      await sheet.getByLabel("Entradas (1)").selectOption(sales);
      await sheet.getByLabel("Saídas (2)").selectOption(marketing);
      await check();
      await button(page, "Definir").click();
      await expect(page.getByText("Categoria definida em 3 linhas.")).toBeVisible();
      await button(page, "Importar 3 lançamentos").click();

      await expect(step(page, "Importação concluída")).toBeFocused();
      await expect(page.getByText(/^3 linhas ficaram de fora: 1 já importada, 1 não selecionada, 1 com erro/)).toBeVisible();
      await check();
      await expect(page).not.toHaveURL(/importacao/);
    });
  }
}

for (const width of [320, 768, 1280]) {
  test(`a commission is settled from its line, only with the keyboard, at ${width}px`, async ({ page }) => {
    const similar = { id: id(80), date: "2026-11-10", description: longText, amount: most, kind: "awaited_commission" as const, status: "pending" as const, can_settle: true };
    await visit(page, { width, search: inPreview, shown: [line(1, { situation: "similar", similar }), line(3)] });
    const question = page.getByRole("radiogroup", { name: /^O que fazer com Linha 1,.*Confira$/ });
    await expect(question.getByRole("radio", { name: "Deixar de fora" })).toBeChecked();
    await question.getByRole("radio", { name: "Deixar de fora" }).focus();
    await page.keyboard.press("ArrowDown");
    await expect(question.getByRole("radio", { name: "É esta comissão" })).toBeChecked();
    await expect(page.getByText(/passa a Efetivado em 10\/12\/2026, em Banco com um nome/)).toBeVisible();
    await expect(page.getByLabel(/^Categoria de Linha 1,/)).toHaveCount(0);
    await page.getByLabel(/^Categoria de Linha 3,/).selectOption(sales);
    await expectAccessible(page, width);
    await button(page, "Importar 1 lançamento e efetivar 1 comissão").press("Enter");
    await expect(step(page, "Importação concluída")).toBeFocused();
    await expect(page.getByText(/^1 lançamento importado e 1 comissão efetivada em/)).toBeVisible();
    await expect(page.getByText(/^PIX RECEBIDO.*: 10\/11\/2026$/)).toBeVisible();
    await expectAccessible(page, width);
  });
}

for (const isLarge of [false, true]) {
  test(`a line settles an entry of money out that still waited, only with the keyboard, at ${isLarge ? "320px with large text" : "1280px"}`, async ({ page }) => {
    const width = isLarge ? 320 : 1280;
    if (isLarge) await largeText(page);
    const similar = { id: id(80), date: "2026-12-09", description: longText, amount: most, kind: "other" as const, status: "pending" as const, can_settle: true };
    await visit(page, { width, search: inPreview, shown: [line(2, { situation: "similar", similar }), line(3)] });
    const question = page.getByRole("radiogroup", { name: /^O que fazer com Linha 2,.*Confira$/ });
    await question.getByRole("radio", { name: "Deixar de fora" }).focus();
    await page.keyboard.press("ArrowDown");
    await expect(question.getByRole("radio", { name: "É este lançamento" })).toBeChecked();
    await expect(page.getByText(/passa a Efetivado em 10\/12\/2026, em Banco com um nome/)).toBeVisible();
    await expect(page.getByLabel(/^Categoria de Linha 2,/)).toHaveCount(0);
    await page.getByLabel(/^Categoria de Linha 3,/).selectOption(sales);
    const confirm = button(page, "Importar 1 lançamento e efetivar 1 lançamento");
    if (isLarge) await expectNothingLost(page, confirm);
    await expectAccessible(page, width);
    await confirm.press("Enter");
    await expect(step(page, "Importação concluída")).toBeFocused();
    await expect(page.getByText(/^1 lançamento importado e 1 lançamento efetivado em/)).toBeVisible();
    if (isLarge) await expectNothingLost(page);
    await expectAccessible(page, width);
  });
}

test("the notice opens the lines to answer and the folded rules, at 320 px with large text", async ({ page }) => {
  const similar = { id: id(80), date: "2026-11-10", description: longText, amount: most, kind: "awaited_commission" as const, status: "pending" as const, can_settle: true };
  await largeText(page);
  await visit(page, { width: 320, search: inPreview, shown: [line(1, { situation: "similar", similar }), line(3)] });
  const note = page.getByRole("note");
  await expect(note.getByText("Movimentos entre contas do mesmo livro.")).toBeHidden();
  await note.getByText("Ver o que deixar de fora").click();
  await expect(note.getByText("Movimentos entre contas do mesmo livro.")).toBeVisible();
  await expectNothingLost(page);
  await expectAccessible(page, 320);
  await button(page, "Mostrar só Confira").press("Enter");
  await expect(page.getByRole("radio", { name: "Confira 1" })).toBeChecked();
  await expect(page.getByRole("heading", { name: "Linhas do arquivo" })).toBeFocused();
  await expect(page.getByRole("checkbox")).toHaveCount(0);
});

test("a file imported before, in part, says what starts unticked, at 320 px with large text", async ({ page }) => {
  await largeText(page);
  const before = (number: number, date: string) => line(number, { situation: "already_imported", date });
  const shown = [before(11, "2026-12-05"), line(1), line(2), before(12, "2026-12-15"), line(3, { date: "2026-12-16" })];
  await visit(page, { width: 320, search: inPreview, shown });
  await expect(page.getByText(/^Se você já tinha começado a conferir/)).toBeVisible();
  await expect(page.getByText(/^Parte deste arquivo já está no livro\. As 2 Novas de 05\/12\/2026 a 15\/12\/2026/)).toBeVisible();
  await expect(page.getByRole("checkbox", { name: /^Linha 1,/ })).not.toBeChecked();
  await expect(page.getByRole("checkbox", { name: /^Linha 3,/ })).toBeChecked();
  await expectNothingLost(page);
  await expectAccessible(page, 320);
});

test("the keyboard skips the lines and imports", async ({ page }) => {
  // Every wait with its own limit: this scene ran out of time twice without saying where. A key press takes no limit
  // from the page, so it needs a step.
  page.setDefaultTimeout(10_000);
  const pressEnter = (where: string) =>
    test.step(`Enter in ${where}`, () => page.keyboard.press("Enter"), { timeout: 5_000 });
  await visit(page, { search: inPreview, shown: [line(1), line(2)] });
  await page.getByLabel(/^Categoria de Linha 1,/).selectOption(sales);
  await page.getByLabel(/^Categoria de Linha 2,/).selectOption(marketing);
  const skip = page.getByRole("link", { name: "Pular para Importar (2 linhas marcadas)" });
  await skip.focus();
  await expect(skip).toBeInViewport({ ratio: 1 });
  await test.step("axe reads the page with the link in sight", () => expectAccessible(page, 1280), { timeout: 15_000 });
  await pressEnter("the link that skips the lines");
  await expect(button(page, "Importar 2 lançamentos")).toBeFocused();
  await pressEnter("the button that imports");
  await expect(step(page, "Importação concluída")).toBeFocused();
});

for (const width of [1280, 1440]) {
  test(`the notice has lines short enough to read, in a box as wide as the page, at ${width}px`, async ({ page }) => {
    await visit(page, { width, search: inPreview });
    const note = page.getByRole("note").first();
    await note.getByText("Ver o que deixar de fora").click();
    const [box, ...texts] = await note.evaluate((alert) =>
      [alert, ...alert.querySelectorAll("p, li")].map((each) => each.getBoundingClientRect().width),
    );
    expect(box).toBeGreaterThan(800);
    expect(texts.length).toBeGreaterThan(2);
    expect(Math.max(...texts)).toBeLessThanOrEqual(640);
  });
}

// Everything the notice can say at once. Its height goes to the log of the run, and from there to the screen spec.
for (const isLarge of [false, true]) {
  test(`the longest notice loses nothing ${isLarge ? "at 320 px with large text" : "at 360px"}`, async ({ page }) => {
    const width = isLarge ? 320 : 360;
    if (isLarge) await largeText(page);
    await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, rental_months_enabled: true } } }));
    const before = (number: number, date: string) => line(number, { situation: "already_imported", date });
    const similar = { id: id(80), date: "2026-12-09", description: longText, amount: most, status: "pending" as const };
    const shown = [
      before(11, "2026-12-05"),
      line(1),
      line(2),
      before(12, "2026-12-15"),
      line(3, { date: "2026-12-16" }),
      line(4, { situation: "similar", similar: { ...similar, kind: "other", can_settle: false } }),
      line(5, { situation: "similar", similar: { ...similar, kind: "awaited_commission", can_settle: true } }),
    ];
    await visit(page, { width, search: inPreview, shown });
    const note = page.getByRole("note");
    const inSight = [
      /^Se você já tinha começado a conferir/,
      /^Parte deste arquivo já está no livro/,
      /^As outras Novas começam marcadas/,
      /^Comissão que caiu com outro valor/,
      /^Desmarque os aluguéis/,
      /^Uma linha pode já estar no livro/,
      /^Uma linha parece repetida/,
    ];
    for (const text of inSight) await expect(note.getByText(text)).toBeVisible();
    console.log(`Height of the longest notice, ${isLarge ? "320 px and large text" : "360 px"}: ${Math.round((await note.boundingBox())!.height)} px`);
    if (isLarge) await expectNothingLost(page);
    await note.getByText("Ver o que deixar de fora").click();
    await expect(note.getByText(/^Desses aluguéis, entram no livro/)).toBeVisible();
    if (isLarge) await expectNothingLost(page);
    await expectAccessible(page, width);
  });
}

const awaited = Array.from({ length: 21 }, (_, index) => ({
  id: id(100 + index),
  description: index === 0 ? longText : `Comissão ${index + 1}`,
  date: "2026-11-10",
  amount: most - 100_000,
}));

for (const width of [320, 768, 1280]) {
  test(`a line settles a commission that came with another amount, only with the keyboard, at ${width}px`, async ({ page }) => {
    await page.route(/\/finance\/books\/[^/]+\/entries\?/, (route) => {
      const { searchParams } = new URL(route.request().url());
      expect(searchParams.get("awaited_in")).toBe(bank);
      const number = Number(searchParams.get("page"));
      const data = awaited.slice((number - 1) * 20, number * 20);
      return route.fulfill({ json: { data, meta: { page: number, per_page: 20, total: awaited.length }, totals: {} } });
    });
    await visit(page, { width, search: inPreview, shown: [line(1), line(2)] });
    await page.getByLabel(/^Categoria de Linha 2,/).selectOption(marketing);
    const trigger = button(page, /^É uma comissão, com outro valor: Linha 1,/);
    await expect(button(page, /outro valor: Linha 2,/)).toHaveCount(0);
    await trigger.press("Enter");
    const sheet = page.getByRole("dialog", { name: "Escolher a comissão" });
    await expect(sheet.getByRole("searchbox")).toBeFocused();
    const chosen = sheet.getByRole("radio", { name: /^PIX RECEBIDO/ });
    await chosen.press("Space");
    await expect(chosen).toBeChecked();
    await expect(sheet.getByText(/Diferença de R\$\s1\.000,00 a mais\./)).toHaveCount(1);
    await expectAccessible(page, width);
    await sheet.getByRole("button", { name: "Próxima" }).press("Enter");
    await expect(sheet.getByRole("radio", { name: /^Comissão 21/ })).toBeVisible();
    await sheet.getByRole("button", { name: "Usar esta comissão" }).press("Enter");
    await expect(sheet).toHaveCount(0);
    await expect(button(page, /^Trocar a comissão: Linha 1,/)).toBeFocused();
    await expect(page.getByLabel(/^Categoria de Linha 1,/)).toHaveCount(0);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    await expectAccessible(page, width);
    await button(page, "Importar 1 lançamento e efetivar 1 comissão").press("Enter");
    await expect(step(page, "Importação concluída")).toBeFocused();
    await expect(page.getByText("Entrou com outro valor:")).toBeVisible();
    await expectAccessible(page, width);
  });
}

test("large text loses nothing while a commission is chosen for a line", async ({ page }) => {
  await largeText(page);
  await page.route(/\/finance\/books\/[^/]+\/entries\?/, (route) =>
    route.fulfill({ json: { data: awaited.slice(0, 20), meta: { page: 1, per_page: 20, total: awaited.length }, totals: {} } }),
  );
  await visit(page, { width: 320, search: inPreview, shown: [line(1)] });
  await button(page, /^É uma comissão, com outro valor: Linha 1,/).click();
  const sheet = page.getByRole("dialog", { name: "Escolher a comissão" });
  await sheet.getByRole("radio", { name: /^PIX RECEBIDO/ }).click();
  const use = sheet.getByRole("button", { name: "Usar esta comissão" });
  await expectNothingLost(page, use);
  await use.click();
  await expect(sheet).toHaveCount(0);
  await expectInReach(button(page, /^Desfazer a escolha: Linha 1,/));
});

for (const width of [360, 768, 1024, 1280]) {
  test(`the largest amounts fit at ${width}px`, async ({ page }) => {
    await visit(page, { width, search: inPreview });
    await expect(page.getByRole("checkbox", { name: /^Linha 2,/ })).toBeVisible();
    await page.getByRole("checkbox", { name: /^Linha 3,|^PIX.*Parece repetida|, Parece repetida$/ }).click();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    const hidden = await page.evaluate(() =>
      [...document.querySelectorAll("[data-slot=table-container], ul, section")].map((box) => box.scrollWidth - box.clientWidth),
    );
    expect(Math.max(...hidden)).toBeLessThanOrEqual(0);
  });
}

test("the text of the file is never read as a page", async ({ page }) => {
  await visit(page, { search: inPreview });
  await expect(page.getByText(`<img src=x onerror="document.title='injected'">`).first()).toBeVisible();
  await expect(page.locator("main img")).toHaveCount(0);
  await expect(page).not.toHaveTitle("injected");
});

test("5.000 lines answer quickly and only one page is drawn", async ({ page }) => {
  const shown = Array.from({ length: 5_000 }, (_, index) => line(index + 1));
  await visit(page, { search: inPreview, shown });
  const last = page.getByRole("checkbox", { name: /^Linha 50,/ });
  await expect(last).toBeChecked();
  await expect(page.getByRole("checkbox", { name: /^Linha/ })).toHaveCount(50);
  const spent = await last.evaluate(async (box: HTMLElement) => {
    const started = performance.now();
    box.click();
    await new Promise((resolve) => requestAnimationFrame(() => setTimeout(resolve)));
    return performance.now() - started;
  });
  expect(spent).toBeLessThan(1_000);
  await expect(button(page, "Importar 4.999 lançamentos")).toBeVisible();
  await button(page, "Próxima").click();
  await expect(page.getByRole("checkbox", { name: /^Linha 51,/ })).toBeVisible();
  await expect(page).toHaveURL(/pagina=2/);
});

for (const [width, height] of [
  [360, 800],
  [1280, 800],
  [640, 360],
  [320, 256],
]) {
  test(`nothing fixed covers the focus at ${width}x${height}`, async ({ page }) => {
    const shown = Array.from({ length: 50 }, (_, index) => line(index + 1));
    await visit(page, { search: inPreview, width, height, shown });
    const bar = page.getByRole("region", { name: "Resumo da importação" });
    const menu = page.getByRole("navigation", { name: "Principal" });
    const top = page.locator("header", { hasText: brandName }).first();
    await page.getByRole("checkbox", { name: /^Linha 1,/ }).focus();
    for (let index = 0; index < 24; index++) {
      await page.keyboard.press("Tab");
      // Safari scrolls to the field only in the next frame.
      await expect(async () => {
        const [focused, fixed] = await Promise.all([page.locator(":focus").boundingBox(), bar.boundingBox()]);
        const end = (focused?.y ?? 0) + (focused?.height ?? 0);
        expect(end).toBeLessThanOrEqual(fixed?.y ?? 0);
        if (width >= 1024) return;
        const [below, above] = await Promise.all([menu.boundingBox(), top.boundingBox()]);
        expect(end).toBeLessThanOrEqual(below?.y ?? 0);
        expect(focused?.y ?? 0).toBeGreaterThanOrEqual((above?.y ?? 0) + (above?.height ?? 0));
      }).toPass({ timeout: 5_000 });
    }
  });
}

test("Conferir brings the repeated lines to the top of the screen", async ({ page }) => {
  const shown = Array.from({ length: 30 }, (_, index) => line(index + 1, index > 9 ? { situation: "similar" } : {}));
  await visit(page, { search: inPreview, width: 360, height: 640, shown });
  await page.getByRole("checkbox", { name: /Parece repetida$/ }).first().click();
  await button(page, "Conferir").click();
  const list = page.getByRole("listitem").filter({ has: page.getByRole("checkbox", { name: /Parece repetida$/ }) }).first();
  await expect.poll(async () => Math.round((await list.boundingBox())?.y ?? 0)).toBeLessThanOrEqual(80);
  await expect(page.getByRole("heading", { name: "Linhas do arquivo" })).toBeFocused();
});

test("the back button of the browser returns to the columns, and leaving asks first", async ({ page }) => {
  await visit(page);
  await attach(page, "extrato.csv", "Data;Histórico;Valor\n");
  await button(page, "Continuar").click();
  await button(page, "Continuar").click();
  await page.getByRole("checkbox", { name: /^Linha 2,/ }).click();
  await page.goBack();
  await expect(step(page, "Diga o que há em cada coluna")).toBeVisible();
  await page.goForward();
  await expect(page.getByRole("checkbox", { name: /^Linha 2,/ })).not.toBeChecked();

  await page.getByRole("link", { name: "Resumo" }).click();
  const dialog = page.getByRole("alertdialog", { name: "Sair sem importar?" });
  await dialog.getByRole("button", { name: "Continuar aqui" }).click();
  await expect(page).toHaveURL(/importar/);
  await page.getByRole("link", { name: "Resumo" }).click();
  await dialog.getByRole("button", { name: "Sair" }).click();
  await expect(page).toHaveURL(/\/financeiro\?/);
  await page.goBack();
  await expect(page.getByRole("checkbox", { name: /^Linha 2,/ })).toBeChecked();
});

test("after a result, leaving another preview still asks", async ({ page }) => {
  await visit(page, { search: `&importacao=${id(91)}`, shown: [line(1)] });
  await button(page, "Voltar").click();
  await attach(page, "extrato.ofx", "OFXHEADER:100");
  await button(page, "Continuar").click();
  await page.getByLabel(/^Categoria de Linha 1,/).selectOption(sales);
  await button(page, "Importar 1 lançamento").click();
  await expect(step(page, "Importação concluída")).toBeVisible();
  await page.goBack();
  await page.goBack();
  await page.getByRole("checkbox", { name: /^Linha 1,/ }).click();
  await page.getByRole("link", { name: "Resumo" }).click();
  await expect(page.getByRole("alertdialog", { name: "Sair sem importar?" })).toBeVisible();
});

test("Importar extrato in Lançamentos opens the import of the same book", async ({ page }) => {
  await page.route("**/api/finance/books/*/entries?*", (route) =>
    route.fulfill({
      json: {
        data: [],
        meta: { page: 1, per_page: 20, total: 0 },
        totals: { income: 0, expense: 0, investment: 0, redemption: 0, contribution: 0, withdrawal: 0 },
      },
    }),
  );
  await page.route("**/api/finance/books/*/catalog", (route) => route.fulfill({ json: { data: catalog } }));
  await page.goto("/financeiro/lancamentos?livro=pessoal&ano=2026&mes=9");
  await button(page, "Mais ações").click();
  await page.getByRole("dialog").getByRole("link", { name: /^Importar extrato/ }).click();
  await expect(page.locator("h1", { hasText: "Importar extrato" })).toBeVisible();
  await expect(page.getByRole("combobox", { name: "Livro" })).toHaveValue("pessoal");
  await expect(step(page, "Escolha o extrato")).toBeVisible();
});

// Only in this branch: the same Enter with one thing changed at a time, and what the browser saw of it.
for (const [name, readsAxe, comesBack, viaLocator] of [
  ["no axe", false, false, false],
  ["axe", true, false, false],
  ["axe, and the page in front again", true, true, false],
  ["no axe, and the key sent to the link", false, false, true],
] as const) {
  test(`probe: Enter in the link, ${name}`, async ({ page }) => {
    page.on("console", (message) => message.text().startsWith("probe") && console.log(`${name} | ${message.text()}`));
    await visit(page, { search: inPreview, shown: [line(1), line(2)] });
    await page.getByLabel(/^Categoria de Linha 1,/).selectOption(sales);
    await page.getByLabel(/^Categoria de Linha 2,/).selectOption(marketing);
    await page.evaluate(() => {
      const label = (node: EventTarget | null) =>
        node instanceof HTMLElement ? `${node.tagName} ${(node.textContent ?? "").slice(0, 30)}` : String(node);
      for (const type of ["keydown", "keypress", "click", "keyup", "focusin", "focusout", "visibilitychange"]) {
        document.addEventListener(type, (event) => console.log(`probe ${type} ${label(event.target)} ${Math.round(performance.now())}`), true);
      }
      window.addEventListener("blur", () => console.log("probe window blur"));
    });
    const skip = page.getByRole("link", { name: "Pular para Importar (2 linhas marcadas)" });
    await skip.focus();
    if (readsAxe) await expectAccessible(page, 1280);
    if (comesBack) await page.bringToFront();
    const press = viaLocator ? skip.press("Enter") : page.keyboard.press("Enter");
    const answer = await Promise.race([
      press.then(() => "answered", (error: Error) => `refused: ${error.message.split("\n")[0]}`),
      new Promise((done) => setTimeout(() => done("no answer in 5 s"), 5_000)),
    ]);
    const now = await Promise.race([
      page.evaluate(() => `${document.activeElement?.tagName} "${document.activeElement?.textContent?.slice(0, 40)}", ${document.visibilityState}, focus ${document.hasFocus()}, ${location.hash}`),
      new Promise((done) => setTimeout(() => done("the page does not answer"), 5_000)),
    ]);
    console.log(`${name} | RESULT ${answer} | ${now}`);
    await expect(button(page, "Importar 2 lançamentos")).toBeFocused();
  });
}
