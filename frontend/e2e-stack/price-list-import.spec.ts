import { randomUUID } from "node:crypto";
import type { BrowserContext, Locator, Page } from "@playwright/test";
import { businessDate, formatDay } from "../components/shared/business-date";
import { xlsxOf } from "../test/spreadsheet";
import { button, expect, get, send, signUpOwner, test, type Schemas } from "./test";

test.describe.configure({ timeout: 180_000 });

const buyer = "Compradora Inventada";
const firstDay = `${businessDate().slice(0, 7)}-01`;
const saved = `Tabela salva. Vale desde ${formatDay(firstDay)}.`;

// One row for each unit, as the developers send, and a floor plan that this development does not have.
const xlsx = {
  name: "tabela.xlsx",
  mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  buffer: Buffer.from(
    xlsxOf({
      rows: [
        ["Residencial Inventado"],
        ["Unidade", "Tipo", "Preço", "Entrada", "Parcela", "Comprador"],
        ["101", "2 Quartos", 596_000, 59_600, 2_500.5, buyer],
        ["102", "3 dorms", 850_000, 85_000, null, buyer],
        ["103", "3 dorms", 800_000, 80_000, null, null],
        ["104", "Cobertura", 1_900_000, 190_000, null, null],
      ],
    }),
  ),
};
// The same, as Excel saves it in Brazil: Windows-1252, and amounts that are only text.
const csv = {
  name: "tabela.csv",
  mimeType: "text/csv",
  buffer: Buffer.from(
    [
      "Unidade;Tipo;Preço;Entrada;Parcela;Comprador",
      `101;2 Quartos;596.000;59.600;2.500,50;${buyer}`,
      `102;3 dorms;850.000;85.000;;${buyer}`,
      "103;3 dorms;800.000;80.000;;",
      "104;Cobertura;1.900.000;190.000;;",
    ].join("\r\n"),
    "latin1",
  ),
};

async function launch(context: BrowserContext, name: string) {
  const { id } = await send<Schemas["DevelopmentDto"]>(context, "POST", "/developments", {
    action_id: randomUUID(),
    name,
    developer_name: "Construtora Exemplo",
    category: "apartment",
    state: "GO",
    city: "Goiânia",
    district: "Setor Bueno",
  });
  for (const plan of ["2 quartos", "3 quartos"]) {
    await send(context, "POST", `/developments/${id}/floor-plans`, {
      action_id: randomUUID(),
      floor_plan: { name: plan, category: "apartment", availability: "available" },
    });
  }
  return id;
}

const listsOf = (context: BrowserContext, id: string) =>
  get<Schemas["PriceListDto"][]>(context, `/developments/${id}/price-lists`);

/** The only price list of the development, without what is never the same in two: ids, versions and hours. */
async function onlyList(context: BrowserContext, id: string) {
  const lists = await listsOf(context, id);
  expect(lists).toHaveLength(1);
  const { starts_on, ends_on, state, prices } = await get<Schemas["PriceListDetailDto"]>(
    context,
    `/developments/${id}/price-lists/${lists[0].id}`,
  );
  const amounts = prices.map(({ floor_plan_name, price_cents, down_payment_cents, installment_cents }) => ({
    plan: floor_plan_name,
    price: price_cents,
    down: down_payment_cents ?? null,
    installment: installment_cents ?? null,
  }));
  return { starts_on, ends_on: ends_on ?? null, state, amounts: amounts.sort((one, other) => one.plan.localeCompare(other.plan)) };
}

const pricesOf = (sheet: Locator, plan: string) => {
  const group = sheet.getByRole("group", { name: new RegExp(`^${plan}`) });
  const field = (label: string) => group.getByRole("textbox", { name: label, exact: true });
  return { price: field("Preço"), down: field("Entrada (opcional)"), installment: field("Parcela por mês (opcional)") };
};

async function typeList(page: Page, id: string) {
  await page.goto(`/imoveis/empreendimentos/${id}`);
  await button(page, "Nova tabela").click();
  const sheet = page.getByRole("dialog", { name: "Nova tabela" });
  await sheet.getByLabel("Vale a partir de").fill(firstDay);
  const two = pricesOf(sheet, "2 quartos");
  await two.price.fill("596000");
  await two.down.fill("59600");
  await two.installment.fill("2500,50");
  const three = pricesOf(sheet, "3 quartos");
  await three.price.fill("800000");
  await three.down.fill("80000");
  await sheet.getByRole("button", { name: "Salvar tabela" }).click();
  await expect(page.getByText(saved).first()).toBeVisible();
}

/** From the file to the form that is checked before saving. */
async function importList(page: Page, id: string, file: typeof xlsx, titlesRow: number) {
  await page.goto(`/imoveis/empreendimentos/${id}`);
  await button(page, "Importar planilha").click();
  const sheet = page.getByRole("dialog", { name: "Importar planilha" });
  const next = () => sheet.getByRole("button", { name: "Continuar" }).click();
  await sheet.locator('input[type="file"]').setInputFiles(file);

  await sheet.getByLabel("Linha dos títulos").selectOption(String(titlesRow));
  await sheet.getByLabel("Planta", { exact: true }).selectOption({ label: "Coluna B: Tipo" });
  await sheet.getByLabel("Preço", { exact: true }).selectOption({ label: "Coluna C: Preço" });
  await sheet.getByLabel("Entrada (opcional)").selectOption({ label: "Coluna D: Entrada" });
  await sheet.getByLabel("Parcela por mês (opcional)").selectOption({ label: "Coluna E: Parcela" });
  await next();
  if (file === csv) {
    await sheet.getByRole("radio", { name: "596.000 é R$ 596.000,00" }).click();
    await next();
  }
  await expect(sheet.getByLabel("2 Quartos", { exact: true }).locator("option:checked")).toHaveText("2 quartos");
  await sheet.getByLabel("3 dorms", { exact: true }).selectOption({ label: "3 quartos" });
  await sheet.getByLabel("Cobertura", { exact: true }).selectOption({ label: "Não usar" });
  await next();
  await sheet.getByRole("radio", { name: /^O menor: R\$ 800\.000,00/ }).click();
  await next();

  const two = pricesOf(sheet, "2 quartos");
  await expect(two.price).toHaveValue("596.000,00");
  await expect(two.down).toHaveValue("59.600,00");
  await expect(two.installment).toHaveValue("2.500,50");
  const three = pricesOf(sheet, "3 quartos");
  await expect(three.price).toHaveValue("800.000,00");
  await expect(three.down).toHaveValue("80.000,00");
  await expect(three.installment).toHaveValue("");
  await sheet.getByLabel("Vale a partir de").fill(firstDay);
  return sheet;
}

test("a price list from a spreadsheet is the same as the typed one, and is saved once", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  await page.emulateMedia({ reducedMotion: "reduce" });
  const typed = await launch(context, "Residencial Digitado");
  const fromXlsx = await launch(context, "Residencial do XLSX");
  const fromCsv = await launch(context, "Residencial do CSV");
  const sent: string[] = [];
  page.on("request", (request) => sent.push(`${request.url()} ${request.postData() ?? ""}`));
  const saves = (id: string) =>
    sent.filter((request) => request.includes(`/developments/${id}/price-lists {`)).map((request) => JSON.parse(request.slice(request.indexOf("{"))));

  await typeList(page, typed);
  const expected = await onlyList(context, typed);
  expect(expected).toEqual({
    starts_on: firstDay,
    ends_on: null,
    state: "in_force",
    amounts: [
      { plan: "2 quartos", price: 59_600_000, down: 5_960_000, installment: 250_050 },
      { plan: "3 quartos", price: 80_000_000, down: 8_000_000, installment: null },
    ],
  });

  await test.step("XLSX, with two clicks on the button that saves", async () => {
    const sheet = await importList(page, fromXlsx, xlsx, 2);
    expect(await listsOf(context, fromXlsx)).toEqual([]);
    const held = Promise.withResolvers<void>();
    await page.route(`**/api/developments/${fromXlsx}/price-lists`, async (route) => {
      if (route.request().method() === "POST") await held.promise;
      await route.continue();
    });
    await sheet.getByRole("button", { name: "Salvar tabela" }).dblclick();
    await expect(sheet.getByRole("button", { name: "Salvando…" })).toBeVisible();
    held.resolve();
    await expect(page.getByText(saved).first()).toBeVisible();
    await expect(sheet).toBeHidden();
    expect(saves(fromXlsx)).toHaveLength(1);
    expect(await onlyList(context, fromXlsx)).toEqual(expected);
  });

  await test.step("CSV, saved again because the answer was lost", async () => {
    const sheet = await importList(page, fromCsv, csv, 1);
    expect(await listsOf(context, fromCsv)).toEqual([]);
    let isLost = false;
    await page.route(`**/api/developments/${fromCsv}/price-lists`, async (route) => {
      if (route.request().method() !== "POST" || isLost) return route.continue();
      isLost = true;
      // The API saves it, and the page never knows.
      expect((await route.fetch()).status()).toBe(201);
      await route.abort();
    });
    const save = sheet.getByRole("button", { name: "Salvar tabela" });
    await save.click();
    await expect(sheet.getByRole("alert")).toBeVisible();
    expect(await onlyList(context, fromCsv)).toEqual(expected);
    await save.click();
    await expect(page.getByText(saved).first()).toBeVisible();
    await expect(sheet).toBeHidden();
    const [first, again, ...others] = saves(fromCsv);
    expect(again).toEqual(first);
    expect(others).toEqual([]);
    expect(await onlyList(context, fromCsv)).toEqual(expected);
  });

  // The other columns of the spreadsheet never leave the browser.
  expect(sent.join("\n")).not.toContain(buyer);
  expect(sent.join("\n")).not.toContain("3 dorms");
});
