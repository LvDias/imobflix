import { randomUUID } from "node:crypto";
import type { Locator, Page } from "@playwright/test";
import { createBook, createEntry, place, statement } from "./finance";
import { button, call, expect, get, heading, newPhone, region, send, signUpOwner, test, type Schemas } from "./test";

/** Today in São Paulo, as the panel of a real person: it always starts from this month and this year. */
const today = new Intl.DateTimeFormat("sv-SE", { timeZone: "America/Sao_Paulo" }).format(Date.now());
const [year, month] = today.split("-").map(Number);
const monthName = new Intl.DateTimeFormat("pt-BR", { month: "long", timeZone: "UTC" }).format(new Date(today));
const thisMonth = `${monthName[0].toUpperCase()}${monthName.slice(1)} de ${year}`;

const creditCard = "Cartão da Ana";
const titles = [
  "Resultado",
  "Receitas",
  "Gastos",
  "Quanto sobra de cada receita",
  "Fatura do cartão",
  "Receitas e gastos por mês",
  "Gastos por categoria",
  "Negócios abertos por etapa",
  "Negócios fechados por mês",
  "Limite disponível",
  "Minha conta",
];

// The page before this one may stay in the document, hidden.
const cardsOf = (page: Page) => page.locator("main section").filter({ visible: true });
const titlesOf = (page: Page) => cardsOf(page).getByRole("heading", { level: 2 });
const shadowOf = (page: Page) => page.locator("[data-place]");

async function boxOf(place: Locator) {
  const box = await place.boundingBox();
  if (!box) throw new Error("It is not on the screen");
  return { ...box, middle: { x: box.x + box.width / 2, y: box.y + box.height / 2 } };
}

const sizesOf = (page: Page) =>
  cardsOf(page).evaluateAll((cards) => cards.map((card) => card.getBoundingClientRect()).map(({ width, height }) => [Math.round(width), Math.round(height)]));

test("a panel is assembled by hand, opens the same on another device, and has the numbers of the screens", async ({ page, context, newContext }) => {
  test.setTimeout(240_000);
  const { email, password } = await signUpOwner(context, "Ana");
  const book = await createBook(context, "Empresa da Ana", "business");
  const credit = await send<{ id: string }>(context, "POST", `/finance/books/${book.id}/cards`, {
    action_id: randomUUID(), name: creditCard, limit: 100_000, closing_day: 5, due_day: 12,
  });
  await createEntry(context, book, { category: "Marketing", date: today, amount: 34_567, description: "Anúncio" });
  const [sales] = (await get<Schemas["CatalogDto"]>(context, `/finance/books/${book.id}/catalog`)).categories.filter(({ group }) => group === "income");
  await createEntry(context, book, { category: sales.name, date: today, amount: 100_000, description: "Venda" });
  // What is still pending is in the total of the summary, and not in the panel.
  await createEntry(context, book, { category: sales.name, date: today, amount: 50_000, description: "Venda a receber", status: "pending" });
  await createEntry(context, book, {
    category: "Marketing", date: today, amount: 30_000, description: "Compra", payment_method: "credit_card", status: "pending", card: credit.id,
  });
  const customer = await send<{ id: string }>(context, "POST", "/contacts", { name: "Bia Inventada", whatsapp: newPhone() });
  const { stage_id } = await send<Schemas["DealDto"]>(context, "POST", "/deals", { contact_id: customer.id, intent: "buy" });
  const stage = (await get<Schemas["StageDto"][]>(context, "/stages")).find(({ id }) => id === stage_id)!;

  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });

  await test.step("the ready panel starts with everything that there is", async () => {
    await page.goto("/painel");
    await expect(cardsOf(page)).toHaveCount(9);
    await expect(region(page, "Receitas")).toContainText("R$ 1.000,00");
    await button(page, "Editar painel").click();
    await expect(page.getByRole("heading", { name: "Editar painel" })).toBeFocused();
  });

  await test.step("a card is dragged to the first place and pulled by its corner", async () => {
    const handle = await boxOf(region(page, "Resultado").locator('[title="Arraste para mover"]'));
    const first = await boxOf(region(page, "Receitas"));
    await page.mouse.move(handle.middle.x, handle.middle.y);
    await page.mouse.down();
    await page.mouse.move(first.middle.x, first.middle.y, { steps: 8 });
    await expect(shadowOf(page)).toHaveCSS("order", "0");
    await page.mouse.up();
    await expect(shadowOf(page)).toHaveCount(0);
    await expect(titlesOf(page).first()).toHaveText("Resultado");

    const before = await boxOf(region(page, "Resultado"));
    await page.mouse.move(before.x + before.width, before.y + before.height);
    await page.mouse.down();
    await page.mouse.move(before.x + before.width + 150, before.y + before.height + 90, { steps: 6 });
    await expect(shadowOf(page)).toBeVisible();
    await page.mouse.up();
    await expect(shadowOf(page)).toHaveCount(0);
    const after = await boxOf(region(page, "Resultado"));
    expect(after.width).toBeGreaterThan(before.width + 50);
    expect(after.height).toBeGreaterThan(before.height + 50);
  });

  await test.step("the limit of the credit card and a formula are put", async () => {
    await button(page, "Pôr cartão").click();
    await page.getByRole("dialog", { name: "Pôr cartão" }).getByRole("button", { name: /^Pôr ?: Limite disponível: Cartão da Ana/ }).click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(shadowOf(page)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(region(page, "Limite disponível")).toHaveCount(0);
    // The keyboard puts it at the end, with no mouse to carry it.
    await button(page, "Pôr cartão").click();
    await page.getByRole("dialog", { name: "Pôr cartão" }).getByRole("button", { name: /^Pôr ?: Limite disponível: Cartão da Ana/ }).press("Enter");
    await expect(region(page, "Limite disponível")).toBeFocused();

    await button(page, "Pôr cartão").click();
    await page.getByRole("button", { name: /^Criar com fórmula/ }).click();
    const sheet = page.getByRole("dialog", { name: "Criar com fórmula" });
    const field = sheet.getByRole("combobox", { name: "Fórmula" });
    await expect(field).toBeFocused();
    await page.keyboard.type("rec");
    await expect(sheet.getByRole("listbox", { name: "Sugestões" })).toBeVisible();
    await page.keyboard.press("Enter");
    await page.keyboard.type("-ga");
    await sheet.getByRole("option", { name: /^Gastos cart/ }).click();
    await expect(field).toHaveValue("=[Receitas]-[Gastos]");
    await expect(sheet.getByRole("region", { name: "Como vai ficar" })).toContainText("R$ 654,33");
    await sheet.getByRole("button", { name: "Pôr no painel" }).click();
    await expect(region(page, "Minha conta")).toBeFocused();
  });

  await test.step("nothing is saved before Pronto, and all of it after", async () => {
    expect(await get<unknown[]>(context, "/dashboards")).toEqual([]);
    await button(page, "Pronto").click();
    await expect(page.getByText("Painel salvo.")).toBeVisible();
    await expect(titlesOf(page)).toHaveText(titles);
    await expect(region(page, "Receitas e gastos por mês").getByRole("img")).toBeVisible();
  });
  const sizes = await sizesOf(page);

  // The settled part of the summary, by its own reading.
  await page.goto(place("", book, { ano: String(year), mes: String(month) }));
  const settled = async () => {
    const lines = await statement(page, thisMonth);
    return ["Receitas", "Gastos", "Resultado"].map((line) => lines[line]);
  };
  await expect.poll(settled).toEqual([
    ["1.500,00", "1.000,00"],
    ["-645,67", "-345,67"],
    ["854,33", "654,33"],
  ]);

  const other = await newContext();
  expect((await call(other, "POST", "/sign-in", { email, password })).status).toBe(200);
  const there = await other.newPage();
  const expectNumbers = async () => {
    await expect(region(there, "Receitas")).toContainText("R$ 1.000,00");
    await expect(region(there, "Gastos")).toContainText("R$ 345,67");
    for (const name of ["Resultado", "Minha conta"]) await expect(region(there, name)).toContainText("R$ 654,33");
    await expect(region(there, "Quanto sobra de cada receita")).toContainText("65,43%");
    await expect(region(there, "Gastos por categoria")).toContainText("Marketing");
    await expect(region(there, "Gastos por categoria")).toContainText("R$ 345,67");
    await expect(region(there, "Receitas e gastos por mês").getByRole("img")).toHaveAccessibleName(/R\$\s1\.000,00.*R\$\s345,67/);
    await expect(region(there, "Negócios abertos por etapa").getByRole("listitem").filter({ hasText: stage.name })).toHaveText(new RegExp(`${stage.name}\\s*1$`));
    await expect(region(there, "Limite disponível")).toContainText("R$ 700,00");
  };

  await test.step("another computer opens it with the same order, sizes and numbers", async () => {
    await there.setViewportSize({ width: 1280, height: 900 });
    await there.emulateMedia({ reducedMotion: "reduce" });
    await there.goto("/painel");
    await expect(titlesOf(there)).toHaveText(titles);
    await expectNumbers();
    await expect.poll(() => sizesOf(there)).toEqual(sizes);
  });

  await test.step("and a phone too, one card below another", async () => {
    await there.setViewportSize({ width: 390, height: 800 });
    await there.reload();
    await expect(titlesOf(there)).toHaveText(titles);
    await expectNumbers();
    expect(new Set((await sizesOf(there)).map(([width]) => width)).size).toBe(1);
  });

  await test.step("the invoice says the same in the panel and in Cartões", async () => {
    const invoice = region(there, "Fatura do cartão");
    await expect(invoice).toContainText("R$ 300,00");
    const days = await invoice.getByText(/^Fecha em /).innerText();
    const limit = (await invoice.getByText(/^Disponível /).innerText()).replace(/\s/g, " ");
    expect(limit).toBe("Disponível R$ 700,00 de R$ 1.000,00");
    await invoice.getByRole("link", { name: `Ver faturas de ${creditCard}` }).click();
    await expect(heading(there, new RegExp(`^${creditCard} · Fatura de `), 2)).toBeVisible();
    const main = there.getByRole("main");
    await expect(main.getByText(days).filter({ visible: true }).first()).toBeVisible();
    await expect(main.getByText("R$ 300,00").filter({ visible: true }).first()).toBeVisible();
    await there.goto(place("/cartoes", book));
    await expect(main.getByText(limit).filter({ visible: true }).first()).toBeVisible();
  });

  await test.step("a new expense reaches the panel only with Atualizar, and the formula with it", async () => {
    await there.goto("/painel");
    await expect(region(there, "Minha conta")).toContainText("R$ 654,33");
    await createEntry(context, book, { category: "Marketing", date: today, amount: 10_000, description: "Outro anúncio" });
    await button(there, "Atualizar").click();
    await expect(region(there, "Gastos")).toContainText("R$ 445,67");
    for (const name of ["Resultado", "Minha conta"]) await expect(region(there, name)).toContainText("R$ 554,33");
    await page.reload();
    await expect.poll(async () => (await settled())[2]).toEqual(["754,33", "554,33"]);
  });

  await test.step("the real server keeps each ready arrangement as another panel, and each one opens on the other computer", async () => {
    const names = ["Visão geral", "Dinheiro do mês", "Vendas e clientes"];
    await page.goto("/painel");
    for (const name of names) {
      await button(page, "Novo painel").click();
      await page.getByRole("dialog", { name: "Novo painel" }).getByRole("radio", { name }).click();
      await button(page, "Criar painel").click();
      await expect(heading(page, name, 1)).toBeVisible();
      await expect(page.getByText("Não foi possível ler estes dados.")).toHaveCount(0);
    }
    const saved = await get<Schemas["DashboardDto"][]>(context, "/dashboards");
    expect(saved.map(({ name }) => name)).toEqual(["Painel", ...names]);
    await there.goto(`/painel?painel=${saved[2].id}`);
    await expect(heading(there, "Dinheiro do mês", 1)).toBeVisible();
    await expect(region(there, "Fatura do cartão")).toContainText("R$ 300,00");
    for (const { id } of saved.slice(1)) await call(context, "DELETE", `/dashboards/${id}`);
    for (const each of [page, there]) await each.goto("/painel");
    await expect(titlesOf(there)).toHaveText(titles);
  });

  await test.step("back to the ready panel in one try, and what was saved is erased for every device", async () => {
    expect(await get<unknown[]>(context, "/dashboards")).toHaveLength(1);
    await button(there, "Opções do painel").click();
    await button(there, "Excluir painel").click();
    await there.getByRole("alertdialog").getByRole("button", { name: "Excluir", exact: true }).click();
    await expect(there.getByText("Painel excluído.")).toBeVisible();
    await expect(there.getByText("Não foi possível concluir.")).toHaveCount(0);
    await expect(button(there, "Editar painel")).toBeVisible();
    await expect(cardsOf(there)).toHaveCount(9);
    await expect(region(there, "Minha conta")).toHaveCount(0);
    expect(await get<unknown[]>(context, "/dashboards")).toEqual([]);
    await page.goto("/painel");
    await expect(cardsOf(page)).toHaveCount(9);
    await expect(region(page, "Minha conta")).toHaveCount(0);
  });
});
