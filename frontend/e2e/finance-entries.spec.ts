import { readFile } from "node:fs/promises";
import type { Page } from "@playwright/test";
import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expectInReach, expectNothingLost, largeText, settled } from "./large-text";
import { expect, test } from "./test";

type Schemas = components["schemas"];

const path = "/financeiro/lancamentos";
const december = "?livro=empresa&ano=2026&mes=12";
const most = 99_999_999_999;
const id = (number: number) => `0193e0a0-0000-7000-8000-${String(number).padStart(12, "0")}`;
const [marketing, partners, contributions, income, company, account, card] = [1, 2, 3, 4, 5, 6, 7].map(id);
const longName = "Banco com um nome bastante comprido para caber";

const category = (categoryId: string, name: string, group: Schemas["EntryGroupDto"]) => ({
  id: categoryId,
  name,
  group,
  version: 1,
});

const catalogs: Record<string, Schemas["CatalogDto"]> = {
  empresa: {
    accounts: [{ id: account, name: longName, version: 1 }],
    cards: [{ id: card, name: "Cartão Azul", limit: 800_000, closing_day: 5, due_day: 12, version: 1 }],
    categories: [
      category(marketing, "Marketing", "expense"),
      category(partners, "Retiradas dos sócios", "withdrawal"),
      category(contributions, "Aportes dos sócios", "contribution"),
    ],
    subcategories: [{ id: id(20), name: "Anúncios em portais", category: marketing, version: 1 }],
    ids_with_entries: [],
  },
  pessoal: {
    accounts: [],
    cards: [],
    categories: [category(income, "Outras receitas", "income"), category(company, "Empresa", "expense")],
    subcategories: [],
    ids_with_entries: [],
  },
};

const entry = (entryId: string, more: Partial<Schemas["EntryDto"]> = {}): Schemas["EntryDto"] => ({
  id: entryId,
  version: 1,
  date: "2026-12-10",
  description: `Lançamento ${entryId}`,
  group: "expense",
  category: { id: marketing, name: "Marketing" },
  payment_method: "pix",
  amount: 50_000,
  status: "settled",
  frequency: "once",
  origin: "manual",
  is_linked: false,
  has_hidden_side: false,
  ...more,
});

const transferred = { origin: "transfer", payment_method: "transfer", transfer_id: "t", is_linked: true } as const;
const sender = entry("saida", {
  ...transferred,
  description: "Retirada para Pessoal",
  group: "withdrawal",
  category: { id: partners, name: "Retiradas dos sócios" },
});
const receiver = entry("entrada", { ...transferred, group: "income", category: { id: income, name: "Outras receitas" } });

const entries = [
  entry("um", {
    description: "Anúncio com uma descrição bastante comprida, que passa de duas linhas na tela do celular (2/12)",
    installment: { number: 2, count: 12 },
    subcategory: { id: id(20), name: "Anúncios em portais" },
    account: { id: account, name: longName },
    amount: most,
    status: "pending",
  }),
  entry("dois", { card: { id: card, name: "Cartão Azul" }, payment_method: "credit_card", status: "pending" }),
  entry("cancelado", { status: "cancelled" }),
  sender,
  ...Array.from({ length: 16 }, (_, index) => entry(`n${index}`, { status: index % 3 ? "settled" : "pending" })),
];

async function visit(page: Page, search: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.route("**/api/finance/books/*/catalog", (route) => {
    const book = new URL(route.request().url()).pathname.split("/").at(-2) ?? "";
    return route.fulfill({ json: { data: catalogs[book] } });
  });
  await page.route(/\/api\/finance\/books\/[^/]+\/entries(\/.*)?(\?.*)?$/, (route) => {
    const request = route.request();
    const { pathname, searchParams } = new URL(request.url());
    if (pathname.endsWith("/invoice")) {
      return route.fulfill({
        json: {
          data: {
            current: { closing_on: "2027-01-05", due_on: "2027-01-12" },
            next: { closing_on: "2027-02-05", due_on: "2027-02-12" },
          },
        },
      });
    }
    if (request.method() === "POST" && pathname.endsWith("/entries")) {
      return route.fulfill({ status: 201, json: { data: [entry("novo", { date: request.postDataJSON().date })] } });
    }
    if (request.method() !== "GET") return route.fulfill({ json: { data: entry("mudado") } });
    if (pathname.endsWith(id(900))) return route.fulfill({ status: 404, json: {} });
    const found = searchParams.has("text") && searchParams.has("month") ? [] : entries;
    const totals = { income: most * 9, expense: most * 9, investment: most, redemption: most, contribution: most, withdrawal: most };
    return route.fulfill({
      json: { data: found, meta: { page: 1, per_page: 20, total: found.length && 45 }, totals },
    });
  });
  await page.route("**/api/finance/transfers/t", (route) =>
    route.fulfill({
      json: {
        data: {
          id: "t",
          version: "v1",
          sender: { book: { id: "empresa", name: "Empresa Exemplo" }, entry: sender },
          receiver: { book: { id: "pessoal", name: "Pessoal" }, entry: receiver },
        },
      },
    }),
  );
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(`${path}${search}`);
  await expect(page.locator("h1", { hasText: "Lançamentos" })).toBeVisible();
  await expect(page).toHaveTitle(`Lançamentos · Financeiro · ${brandName}`);
}

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const sheet = (page: Page, name: string) => page.getByRole("dialog", { name });

for (const width of [320, 1280]) {
  test(`a commission settled by mistake goes back to waiting with the day it is expected, at ${width}px`, async ({ page }) => {
    await visit(page, december, width);
    const commission = entry("comissao", { origin: "commission", description: "Comissão da Casa Inventada", account: { id: "errada", name: "Conta errada" } });
    const sent: Schemas["UpdateEntryBody"][] = [];
    await page.route(/\/entries(\/comissao)?(\?.*)?$/, (route) => {
      if (route.request().method() === "PUT") {
        sent.push(route.request().postDataJSON());
        return route.fulfill({ json: { data: commission } });
      }
      const totals = { income: 50_000, expense: 0, investment: 0, redemption: 0, contribution: 0, withdrawal: 0 };
      return route.fulfill({ json: { data: [commission], meta: { page: 1, per_page: 20, total: 1 }, totals } });
    });
    await page.reload();
    await button(page, "Comissão da Casa Inventada").click();
    const form = sheet(page, "Editar lançamento");
    await form.getByRole("radio", { name: "Aguardando" }).click();
    const date = form.getByLabel("Data", { exact: true });
    await expect(date).toHaveValue("");
    await expect(form.getByLabel("Conta ou cartão")).toHaveValue("");
    await expect(form.getByText(/^Informe em Data quando você espera receber\. Em Conta ou cartão, deixe Sem conta/)).toBeVisible();
    await button(page, "Salvar").click();
    await expect(date).toBeFocused();
    await expectAccessible(page, width);
    await date.fill("2027-01-20");
    await button(page, "Salvar").click();
    await expect(form).toBeHidden();
    expect(sent).toHaveLength(1);
    expect(sent[0]).toMatchObject({ status: "pending", date: "2027-01-20", account: null });
  });
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}px ${colorScheme}`;
    const check = (page: Page) => expectAccessible(page, width);

    test(`list, filters and settlement have no axe violations at ${at}`, async ({ page }) => {
      await visit(page, december, width, colorScheme);
      await expect(button(page, "Lançamento dois")).toBeVisible();
      await check(page);

      await button(page, width === 360 ? "Filtros" : "Mais filtros").click();
      await expect(page.getByLabel("Forma")).toBeVisible();
      await check(page);
      if (width === 360) await button(page, "Aplicar").click();

      await button(page, "Marcar como efetivado: Lançamento n0").click();
      await expect(sheet(page, "Marcar como efetivado")).toBeVisible();
      await check(page);
    });

    test(`new and saved entries have no axe violations at ${at}`, async ({ page }) => {
      await visit(page, `${december}&novo=1`, width, colorScheme);
      const form = sheet(page, "Novo lançamento");
      await expect(form.getByLabel("Valor em reais")).toBeFocused();
      if (width === 360) await form.getByRole("button", { name: /Mudar/ }).click();
      await expect(form.getByLabel("Conta ou cartão")).toBeVisible();
      await check(page);
      await form.getByRole("button", { name: /^Mais detalhes/ }).click();
      await form.getByRole("checkbox", { name: "Parcelar" }).click();
      await form.getByRole("button", { name: "Salvar", exact: true }).click();
      await expect(form.getByText("Escolha uma categoria.")).toBeVisible();
      await check(page);
      await form.getByRole("button", { name: "Cancelar" }).click();
      await button(page, "Descartar").click();
      await expect(form).toBeHidden();

      await button(page, "Lançamento dois").click();
      await page.getByRole("button", { name: /^Fatura de .* Mover de fatura$/ }).click();
      await expect(button(page, "Mover para a próxima fatura")).toBeVisible();
      await check(page);
      await page.keyboard.press("Escape");
      await expect(sheet(page, "Editar lançamento")).toBeHidden();

      await page.getByRole("button", { name: /^Anúncio com uma descrição/ }).click();
      await button(page, "Excluir").click();
      await expect(page.getByRole("alertdialog", { name: "Excluir este lançamento?" })).toBeVisible();
      await check(page);
    });

    test(`transfers and personal money have no axe violations at ${at}`, async ({ page }) => {
      await visit(page, december, width, colorScheme);
      await button(page, "Mais ações").click();
      await expect(button(page, "Transferência entre livros")).toBeVisible();
      await check(page);
      await button(page, "Transferência entre livros").click();
      const transfer = sheet(page, "Transferência entre livros");
      await transfer.getByLabel("Valor em reais").fill("999.999.999,99");
      await check(page);
      await transfer.getByRole("button", { name: "Continuar" }).click();
      await expect(transfer.getByRole("heading", { level: 3, name: "Descrição e categorias" })).toBeFocused();
      await expect(transfer.getByText(/^Sai R\$\s999\.999\.999,99 de Empresa Exemplo/)).toBeVisible();
      await check(page);
      await transfer.getByRole("button", { name: "Cancelar" }).click();
      await button(page, "Descartar").click();
      await expect(transfer).toBeHidden();

      await button(page, "Mais ações").click();
      await button(page, "Gasto pago com dinheiro pessoal").click();
      const personal = sheet(page, "Gasto pago com dinheiro pessoal");
      await personal.getByLabel("Valor em reais").fill("50,00");
      await personal.getByLabel("Descrição").fill("Placa");
      await personal.getByLabel("Categoria do gasto").selectOption({ label: "Marketing" });
      await check(page);
      await personal.getByRole("button", { name: "Continuar" }).click();
      await page.getByLabel("Livro pessoal de onde saiu (opcional)").selectOption("pessoal");
      await expect(page.getByText("O gasto também aparece em Pessoal, na categoria Empresa.")).toBeVisible();
      await check(page);
      await personal.getByRole("button", { name: "Cancelar" }).click();
      await button(page, "Descartar").click();

      await button(page, "Retirada para Pessoal").click();
      await button(page, "abra a transferência").click();
      const side = page.getByRole("button", { name: /^Em Pessoal/ });
      await expect(side).toHaveAttribute("aria-expanded", "false");
      await check(page);
      await side.click();
      await expect(page.getByLabel("Categoria em Pessoal")).toBeVisible();
      await check(page);
    });
  }
}

for (const width of [360, 768, 1024, 1280]) {
  test(`the largest amounts fit at ${width}px`, async ({ page }) => {
    await visit(page, december, width);
    await expect(button(page, "Lançamento dois")).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    const hidden = await page.evaluate(() =>
      [...document.querySelectorAll("[data-slot=table-container], dl")].map((box) => box.scrollWidth - box.clientWidth),
    );
    expect(Math.max(...hidden)).toBeLessThanOrEqual(0);
  });
}

for (const width of [360, 1280]) {
  test(`the keyboard saves every page of the entries as a spreadsheet at ${width}px`, async ({ page }) => {
    await visit(page, december, width);
    const all = Array.from({ length: 120 }, (_, index) => entry(`p${index}`));
    all[0].description = '=HYPERLINK("http://exemplo";"Ação")';
    all[1].note = "Primeira linha\nsegunda; com ponto e vírgula";
    await page.route(/\/entries\?.*per_page=100/, (route) => {
      const at = Number(new URL(route.request().url()).searchParams.get("page"));
      const totals = { income: 0, expense: 6_000_000, investment: 0, redemption: 0, contribution: 0, withdrawal: 0 };
      return route.fulfill({
        json: { data: all.slice((at - 1) * 100, at * 100), meta: { page: at, per_page: 100, total: all.length }, totals },
      });
    });
    const download = button(page, "Baixar em planilha");
    await download.focus();
    await expectAccessible(page, width);
    const saving = page.waitForEvent("download");
    await page.keyboard.press("Enter");
    const saved = await saving;
    expect(saved.suggestedFilename()).toBe("imobflix-lancamentos-de-dezembro-de-2026.csv");
    const lines = (await readFile(await saved.path(), "utf8")).split("\r\n");
    expect(lines[0]).toMatch(/^\ufeff"Data";"Descrição";"Grupo"/);
    expect(lines[1]).toBe(
      `"10/12/2026";"'=HYPERLINK(""http://exemplo"";""Ação"")";"Gasto";"Marketing";;"Pix";;"Efetivado";-500,00;;`,
    );
    expect(lines[2]).toMatch(/;"Primeira linha\nsegunda; com ponto e vírgula"$/);
    expect(lines[120]).toContain('"Lançamento p119"');
    expect(lines.slice(121)).toEqual(["", '"Período: dezembro de 2026."', '"Livro: Empresa Exemplo"', ""]);
    await expect(page.getByText("Arquivo baixado.")).toBeVisible();
    await expect(download).toBeFocused();
  });
}

test("quick entry on the phone fits above the keyboard and is saved without moving sideways", async ({ page }) => {
  await visit(page, "?livro=empresa&novo=1", 360);
  const form = sheet(page, "Novo lançamento");
  await expect(form.getByLabel("Valor em reais")).toBeFocused();
  await expect(form.getByLabel("Valor em reais")).toHaveAttribute("inputmode", "decimal");
  const [title, last] = await Promise.all([
    form.getByRole("heading", { name: "Novo lançamento" }).boundingBox(),
    form.getByLabel("Categoria").boundingBox(),
  ]);
  expect((last?.y ?? 0) + (last?.height ?? 0) - (title?.y ?? 0)).toBeLessThanOrEqual(480);
  await page.keyboard.type("1234,5");
  await form.getByLabel("Descrição").fill("Anúncio");
  await form.getByLabel("Categoria").selectOption("Marketing");
  await button(page, "Salvar").click();
  await expect(page.getByText("Lançamento salvo.")).toBeVisible();
  await expect(form).toBeHidden();
  await expect(page).not.toHaveURL(/novo=1/);
});

for (const isLarge of [false, true]) {
  test(`a notice does not cover the floating button at 320px${isLarge ? " with large text" : ""}`, async ({ page }) => {
    if (isLarge) await largeText(page);
    await visit(page, "?livro=empresa&novo=1", 320);
    const form = sheet(page, "Novo lançamento");
    await form.getByLabel("Valor em reais").fill("1234,50");
    await form.getByLabel("Descrição").fill("Anúncio");
    await form.getByLabel("Categoria").selectOption("Marketing");
    await button(page, "Salvar").click();
    await expect(form).toBeHidden();
    const notice = page.locator("[data-sonner-toast]").filter({ hasText: "Lançamento salvo." });
    // A finger on it stops its clock: it would be there for as long as the person needs the button.
    await notice.hover();
    await settled(page);
    await expect(notice).toHaveCSS("font-size", isLarge ? "26px" : "13px");
    const [box, add] = [(await notice.boundingBox())!, (await button(page, "Novo lançamento").boundingBox())!];
    expect(box.y + box.height).toBeLessThanOrEqual(add.y);
  });
}

test("on a computer, the notice of a save goes to the corner, away from the pointer that saved", async ({ page }) => {
  await visit(page, "?livro=empresa&novo=1", 1280);
  const form = sheet(page, "Novo lançamento");
  await form.getByLabel("Valor em reais").fill("1234,50");
  await form.getByLabel("Descrição").fill("Anúncio");
  await form.getByLabel("Categoria").selectOption("Marketing");
  await button(page, "Salvar").click();
  await expect(form).toBeHidden();
  const notice = page.locator("[data-sonner-toast]").filter({ hasText: "Lançamento salvo." });
  await expect(notice).toBeInViewport({ ratio: 0.99 });
  await settled(page);
  const box = (await notice.boundingBox())!;
  expect(page.viewportSize()!.height - box.y - box.height).toBeCloseTo(24, 0);
});

test("the fixed button covers neither the last row nor the focus", async ({ page }) => {
  await visit(page, december, 360);
  const add = button(page, "Novo lançamento");
  await button(page, "Lançamento n15").focus();
  const covers = async (name: string) => {
    const [fixed, target] = await Promise.all([add.boundingBox(), button(page, name).boundingBox()]);
    return (target?.y ?? 0) + (target?.height ?? 0) > (fixed?.y ?? 0);
  };
  expect(await covers("Lançamento n15")).toBe(false);
  await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
  expect(await covers("Próxima")).toBe(false);
});

test("the search of a notice opens filtered, and the keyboard clears it", async ({ page }) => {
  await visit(page, "?livro=empresa&ano=2026&mes=9&busca=Aluguel", 1280);
  await expect(page.getByLabel("Buscar")).toHaveValue("Aluguel");
  await expect(page.getByText("Nada em setembro de 2026")).toBeVisible();
  await button(page, "Limpar filtros").press("Enter");
  await expect(page.getByLabel("Buscar")).toBeFocused();
  await expect(button(page, "Lançamento dois")).toBeVisible();
  await expect(page).not.toHaveURL(/busca/);
});

for (const width of [320, 360, 1280]) {
  test(`the one entry of a link has a way back to the month, ${width}px`, async ({ page }) => {
    if (width === 320) await largeText(page);
    await visit(page, `${december}&lancamento=${id(900)}`, width);
    await expect(page.getByText("Não encontramos este lançamento")).toBeVisible();
    await expectAccessible(page, width);
    await page.route(`**/entries/${id(900)}`, (route) => route.fulfill({ json: { data: { ...entries[1], id: id(900) } } }));
    await page.reload();
    await expect(button(page, "Lançamento dois")).toBeVisible();
    await expect(button(page, "Lançamento n15")).toHaveCount(0);
    if (width === 320) await expectNothingLost(page);
    await expectAccessible(page, width);
    const all = button(page, "Ver todos os lançamentos");
    await expectInReach(all);
    await all.press("Enter");
    await expect(page.getByRole("heading", { name: "Lista de lançamentos" })).toBeFocused();
    await expect(button(page, "Lançamento n15")).toBeVisible();
    await expect(page).not.toHaveURL(/lancamento=/);
  });
}

test("a filter on the phone leaves the one entry of a link", async ({ page }) => {
  await page.route(`**/entries/${id(900)}`, (route) => route.fulfill({ json: { data: { ...entries[1], id: id(900) } } }));
  await visit(page, `${december}&lancamento=${id(900)}`, 360);
  await expect(page.getByText("Só o lançamento que você abriu.")).toBeVisible();
  await button(page, "Filtros").click();
  await page.getByRole("dialog", { name: "Filtros" }).getByLabel("Situação").selectOption("Efetivado");
  await button(page, "Aplicar").click();
  await expect(button(page, "Filtros (1)")).toBeVisible();
  await expect(page.getByText("Só o lançamento que você abriu.")).toHaveCount(0);
  await expect(page).not.toHaveURL(/lancamento=/);
});

test("a search with nothing in January looks in the year before, at 320 px with large text", async ({ page }) => {
  await largeText(page);
  await visit(page, "?livro=empresa&ano=2027&mes=1&busca=Aluguel", 320);
  await expect(page.getByText("Nada em janeiro de 2027")).toBeVisible();
  await expectNothingLost(page);
  await expectInReach(button(page, "Buscar em todo o ano de 2027"));
  await expectAccessible(page, 320);
  await button(page, "Buscar em todo o ano de 2026").press("Enter");
  await expect(page.getByRole("heading", { name: "Lista de lançamentos" })).toBeFocused();
  await expect(button(page, "Lançamento dois")).toBeVisible();
  await expect(page.getByLabel("Buscar")).toHaveValue("Aluguel");
  await expect(page).toHaveURL(/ano=2026&mes=todos/);
});

test("a search that finds something in the month offers the whole year below it, at 320 px with large text", async ({ page }) => {
  await largeText(page);
  await visit(page, `${december}&busca=Aluguel`, 320);
  await page.route(/\/entries\?/, (route) => {
    const totals = { income: 0, expense: 50_000, investment: 0, redemption: 0, contribution: 0, withdrawal: 0 };
    const found = new URL(route.request().url()).searchParams.has("month") ? entries.slice(1, 2) : entries;
    return route.fulfill({ json: { data: found, meta: { page: 1, per_page: 20, total: found.length }, totals } });
  });
  await page.reload();
  await expect(button(page, "Lançamento dois")).toBeVisible();
  await expect(page.getByText("Esta busca olhou só dezembro de 2026.")).toBeVisible();
  await expectNothingLost(page);
  const wider = button(page, "Buscar em todo o ano de 2026");
  await expectInReach(wider);
  await expectAccessible(page, 320);
  await wider.press("Enter");
  await expect(page.getByRole("heading", { name: "Lista de lançamentos" })).toBeFocused();
  await expect(button(page, "Lançamento n0")).toBeVisible();
  await expect(wider).toHaveCount(0);
});

test("the sheet gives the focus back to what opened it", async ({ page }) => {
  await visit(page, december, 1280);
  const row = button(page, "Lançamento dois");
  await row.press("Enter");
  await expect(page.getByRole("heading", { name: "Editar lançamento" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(row).toBeFocused();
});

test("a link opens its own sheet, also after Lançamentos was open", async ({ page }) => {
  await visit(page, december, 1280);
  // The numbers do not matter here; without an answer the book would count as lost.
  await page.route(/\/api\/finance\/books\/[^/]+\/(summary|cash-flow)\?/, (route) => route.fulfill({ status: 500, json: {} }));
  const areas = page.getByRole("navigation", { name: "Financeiro" });
  for (const [link, name] of [
    ["Mais ações", "Mais ações"],
    ["Novo lançamento", "Novo lançamento"],
    ["Mais ações", "Mais ações"],
  ]) {
    await areas.getByRole("link", { name: "Resumo" }).click();
    await page.getByRole("link", { name: link, exact: true }).click();
    await expect(sheet(page, name)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toBeHidden();
    await expect(page).not.toHaveURL(/novo=/);
  }
});

test("Lançar no cartão starts on that card, never on the one of the last entry", async ({ page }) => {
  const green = id(8);
  const usage = (cardId: string, name: string): Schemas["CardUsageDto"] => {
    const invoice = { closing_on: "2027-01-05", due_on: "2027-01-12", status: "open", total: 0, pending: 0, pending_count: 0, settled: 0 } as const;
    return { id: cardId, name, limit: 800_000, closing_day: 5, due_day: 12, used: 0, available: 800_000, invoice };
  };
  const cards = [usage(card, "Cartão Azul"), usage(green, "Cartão Verde")];
  await page.route("**/api/finance/books/empresa/cards", (route) => route.fulfill({ json: { data: cards } }));
  await page.route("**/api/finance/books/empresa/cards/*/invoices/*", (route) => {
    const { id: cardId, name, invoice } = cards.find((each) => route.request().url().includes(each.id)) ?? cards[0];
    return route.fulfill({ json: { data: { card: { id: cardId, name }, summary: invoice, entries: [], payments: [] } } });
  });
  await visit(page, december, 1280);
  await page.route("**/api/finance/books/empresa/catalog", (route) =>
    route.fulfill({ json: { data: { ...catalogs.empresa, cards: cards.map((each) => ({ ...each, version: 1 })) } } }),
  );
  await page.reload();
  const form = sheet(page, "Novo lançamento");
  const source = form.getByLabel("Conta ou cartão");
  const launchOn = async (name: string) => {
    await page.getByRole("link", { name: "Cartões", exact: true }).click();
    await page.getByRole("link", { name: `Ver faturas de ${name}` }).click();
    await page.getByRole("link", { name: "Lançar no cartão" }).click();
  };

  await launchOn("Cartão Azul");
  await expect(source).toHaveValue(`cartao-${card}`);
  await form.getByLabel("Valor em reais").fill("12");
  await form.getByLabel("Descrição").fill("Anúncio");
  await form.getByLabel("Categoria").selectOption("Marketing");
  await form.getByRole("button", { name: "Salvar e lançar outro" }).click();
  await expect(form.getByLabel("Descrição")).toHaveValue("");
  await expect(source).toHaveValue(`cartao-${card}`);
  await page.keyboard.press("Escape");
  await expect(form).toBeHidden();

  await launchOn("Cartão Verde");
  await expect(source).toHaveValue(`cartao-${green}`);
  await page.goBack();
  await launchOn("Cartão Azul");
  await expect(source).toHaveValue(`cartao-${card}`);
});

test("neither the bar on top nor the floating button covers the focus in the list at 320x256", async ({ page }) => {
  test.setTimeout(60_000);
  await visit(page, december, 320);
  await expect(button(page, "Lançamento dois")).toBeVisible();
  await page.setViewportSize({ width: 320, height: 256 });
  const bar = (await page.locator("header", { hasText: brandName }).first().boundingBox())!;
  const action = (await button(page, "Novo lançamento").boundingBox())!;
  const first = button(page, "Filtros");
  const last = button(page, "Lançamento n15");
  await first.focus();
  for (const [key, end] of [["Tab", last], ["Shift+Tab", first]] as const) {
    let seen = 0;
    for (let step = 0; step < 40; step++) {
      await page.keyboard.press(key);
      const focused = page.locator(":focus");
      const name = `${key} ${step}: ${await focused.textContent()}`;
      // What has two lines is almost as tall as the room left between the two.
      if ((await focused.boundingBox())!.height <= 44) {
        seen++;
        // Safari scrolls to the field only in the next frame.
        await expect(async () => {
          const box = (await focused.boundingBox())!;
          expect(box.y, name).toBeGreaterThanOrEqual(bar.y + bar.height);
          if (box.x + box.width > action.x) expect(box.y + box.height, name).toBeLessThanOrEqual(action.y);
        }).toPass({ timeout: 3_000 });
      }
      if (await end.evaluate((node) => node === document.activeElement)) break;
    }
    await expect(end).toBeFocused();
    expect(seen).toBeGreaterThan(15);
  }
});
