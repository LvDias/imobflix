import { randomUUID } from "node:crypto";
import type { BrowserContext } from "@playwright/test";
import { businessDate, formatDay } from "../components/shared/business-date";
import { checkedLongAgo } from "./stack";
import { button, call, expect, get, heading, send, signUpOwner, test, type Schemas } from "./test";

test.describe.configure({ timeout: 180_000 });

type Development = Schemas["DevelopmentDto"];

// The images are left out: the API does not serve them yet, so the record shows that they did not load.
const name = "Residencial Inventado";
const plan = "2 quartos";
const firstDay = `${businessDate().slice(0, 7)}-01`;

test("a development goes from the registration to a price list, removed and restored", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  await page.emulateMedia({ reducedMotion: "reduce" });
  const sheet = (title: string) => page.getByRole("dialog", { name: title });
  const section = (title: string) => page.getByRole("region", { name: title, exact: true }).filter({ visible: true });
  const money = (label: string) => page.getByRole("textbox", { name: label, exact: true });
  const said = (message: string) => expect(page.getByText(message).first()).toBeVisible();
  const plans = section("Plantas e preços");

  await page.goto("/");
  await page.getByRole("navigation", { name: "Principal" }).getByRole("link", { name: "Imóveis" }).click();
  await page.getByRole("navigation", { name: "Partes de Imóveis" }).getByRole("link", { name: "Empreendimentos" }).click();
  await expect(page.getByText("Nenhum empreendimento ainda")).toBeVisible();

  await test.step("registers with the developer", async () => {
    await button(page, "Cadastrar empreendimento").first().click();
    const form = sheet("Cadastrar empreendimento");
    await form.getByLabel("Nome do empreendimento").fill(name);
    await form.getByLabel("Construtora").fill("Construtora Exemplo");
    await form.getByLabel("Categoria principal").selectOption("Apartamento");
    await form.getByLabel("Estado (UF)").selectOption("GO");
    await form.getByLabel("Cidade").fill("Goiânia");
    await form.getByLabel("Bairro").fill("Setor Bueno");
    await form.getByRole("button", { name: "Salvar" }).click();
    await said("Empreendimento cadastrado.");
    await expect(heading(page, name)).toBeVisible();
    await expect(page).toHaveURL(/\/imoveis\/empreendimentos\/[0-9a-f-]{36}$/);
    await expect(page.getByText("Construtora Exemplo · ").filter({ visible: true }).first()).toBeVisible();
    await expect(button(page, "Faltam 7 dados")).toBeVisible();
  });
  const record = page.url();
  const id = new URL(record).pathname.split("/").at(-1)!;
  const read = () => get<Development>(context, `/developments/${id}`);

  await test.step("adds a floor plan", async () => {
    await button(page, "Adicionar planta").click();
    const form = sheet("Adicionar planta");
    await form.getByLabel("Nome da planta").fill(plan);
    await form.getByLabel("Categoria").selectOption("Apartamento");
    await form.getByLabel("Área privativa (m²)").fill("65,5");
    await form.getByLabel("Quartos").fill("2");
    await form.getByRole("radio", { name: "Disponível", exact: true }).click();
    await form.getByRole("button", { name: "Salvar" }).click();
    await said("Planta adicionada.");
    await expect(heading(page, plan, 3)).toBeFocused();
    await expect(plans).toContainText("65,5 m²");
    await expect(plans).toContainText("Preço não informado");
  });

  await test.step("saves the price list that is in force", async () => {
    await button(page, "Nova tabela").click();
    const form = sheet("Nova tabela");
    await form.getByLabel("Vale a partir de").fill(firstDay);
    await money("Preço").fill("500000");
    await money("Entrada (opcional)").fill("50000");
    await money("Parcela por mês (opcional)").fill("2500");
    await form.getByRole("button", { name: "Salvar tabela" }).click();
    await said(`Tabela salva. Vale desde ${formatDay(firstDay)}.`);
    await expect(button(page, "Corrigir tabela")).toBeFocused();
    await expect(plans).toContainText("R$ 500.000,00");
    await expect(plans).toContainText("Entrada R$ 50.000,00 · Parcela R$ 2.500,00 por mês");
    await expect(button(page, "Faltam 6 dados")).toBeVisible();
  });

  await test.step("corrects it, and the list tells what changed", async () => {
    await button(page, "Corrigir tabela").click();
    const form = sheet("Corrigir tabela");
    await expect(form.getByLabel("Vale a partir de")).toHaveValue(firstDay);
    await money("Preço").fill("520000");
    await expect(form.getByText("Antes: R$ 500.000,00")).toBeVisible();
    await form.getByRole("button", { name: "Salvar tabela" }).click();
    await expect(form).toBeHidden();
    await expect(plans).toContainText("R$ 520.000,00");
    await expect(plans).not.toContainText("R$ 500.000,00");

    await button(page, "Todas as tabelas (1)").click();
    const all = sheet("Todas as tabelas");
    await expect(all.getByText("Em vigor")).toBeVisible();
    await all.getByRole("button", { name: `Preços da tabela de ${formatDay(firstDay)}` }).click();
    await expect(all).toContainText(`${plan}: de R$ 500.000,00 → para R$ 520.000,00`);
    await page.keyboard.press("Escape");
    await expect(all).toBeHidden();
  });

  await test.step("saves one that waits, which changes no price, and removes it", async () => {
    const day = formatDay(businessDate(30));
    await button(page, "Nova tabela").click();
    const form = sheet("Nova tabela");
    await expect(money("Preço")).toHaveValue("520.000,00");
    await form.getByLabel("Vale a partir de").fill(businessDate(30));
    await money("Preço").fill("600000");
    await form.getByRole("button", { name: "Salvar tabela" }).click();
    await said(`Tabela salva. Ela entra em ${day}.`);
    await expect(plans).toContainText(`Nova tabela a partir de ${day}.`);
    await expect(plans).toContainText("R$ 520.000,00");
    await expect(plans).not.toContainText("R$ 600.000,00");
    expect((await read()).lowest_price_cents).toBe(52_000_000);

    await button(page, `Ver a tabela de ${day}`).click();
    const all = sheet("Todas as tabelas");
    await expect(all.getByRole("listitem")).toHaveCount(2);
    await expect(all.getByRole("button", { name: /^Remover/ })).toHaveCount(1);
    await all.getByRole("button", { name: `Remover da tabela de ${day}` }).click();
    const question = page.getByRole("alertdialog", { name: `Remover a tabela de ${day}?` });
    await expect(question).toContainText("Ela ainda não começou. A atual continua.");
    await question.getByRole("button", { name: "Remover" }).click();
    await said("Tabela removida.");
    await expect(all.getByRole("listitem")).toHaveCount(1);
    // The row that stays or, when the API answers before the question is gone, the title.
    await expect(all.locator("li:focus, h2:focus")).toHaveCount(1);
    await page.keyboard.press("Escape");
    await expect(all).toBeHidden();
    await expect(heading(page, "Plantas e preços", 2)).toBeFocused();
    await expect(button(page, "Todas as tabelas (1)")).toBeVisible();
  });

  await test.step("notes that the availability was checked today", async () => {
    checkedLongAgo((await read()).floor_plans[0].id);
    await page.reload();
    await expect(plans).toContainText(`Conferido em ${formatDay(businessDate(-30))}`);
    await button(page, `Conferi agora ${plan}`).click();
    await said("Conferência de hoje anotada.");
    await expect(plans).toContainText(`Conferido em ${formatDay(businessDate())}`);
  });

  const before = await read();
  await test.step("removes and restores it, with the floor plan and the prices", async () => {
    await button(page, "Remover empreendimento").click();
    const question = page.getByRole("alertdialog", { name: `Remover ${name}?` });
    await question.getByRole("button", { name: "Remover empreendimento" }).click();
    await said("Empreendimento removido.");
    await expect(page).toHaveURL(/\/imoveis\/empreendimentos$/);
    await expect(page.getByText("Nenhum empreendimento ainda").filter({ visible: true })).toBeVisible();
    await page.goto(record);
    await expect(heading(page, "Não encontramos este empreendimento")).toBeVisible();

    await page.goto("/imoveis/empreendimentos");
    await page.getByRole("link", { name: "Empreendimentos removidos" }).click();
    await expect(heading(page, "Empreendimentos removidos")).toBeVisible();
    await button(page, `Restaurar ${name}`).click();
    await said("Empreendimento restaurado.");
    await page.getByRole("button", { name: "Abrir", exact: true }).click();
    await expect(heading(page, name)).toBeVisible();
    await expect(plans).toContainText("R$ 520.000,00");
    expect(await read()).toEqual({ ...before, version: expect.any(Number), updated_at: expect.any(String) });

    const history = section("Histórico");
    for (const line of [
      "Empreendimento cadastrado",
      `Planta adicionada: ${plan}`,
      `Tabela de ${formatDay(firstDay)} adicionada`,
      `Tabela de ${formatDay(firstDay)} corrigida`,
      // The one that did not start is erased, with its day.
      "Tabela de preços removida",
      "Empreendimento removido",
      "Empreendimento restaurado",
    ]) {
      await expect(history).toContainText(line);
    }
  });

  await test.step("the card of the list has the lowest price", async () => {
    await page.goto("/imoveis/empreendimentos");
    const card = page.getByRole("listitem").filter({ has: page.getByRole("link", { name, exact: true }) });
    await expect(card).toContainText("Construtora Exemplo");
    await expect(card).toContainText("a partir de R$ 520.000,00");
  });
});

const terms = {
  name,
  developer_name: "Construtora Exemplo",
  category: "apartment",
  state: "GO",
  city: "Goiânia",
  district: "Setor Bueno",
} as const;
const register = (context: BrowserContext) =>
  send<Development>(context, "POST", "/developments", { action_id: randomUUID(), ...terms });
const floorPlan = { name: plan, category: "apartment", availability: "available" };

test("another account cannot see or change a development", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const { developer, id } = await register(context);
  const one = `/developments/${id}`;
  const { id: planId } = await send<Schemas["FloorPlanDto"]>(context, "POST", `${one}/floor-plans`, {
    action_id: randomUUID(),
    floor_plan: floorPlan,
  });
  const listOf = async (starts_on: string) => ({
    catalog_version: (await get<Development>(context, one)).catalog_version,
    starts_on,
    prices: [{ floor_plan_id: planId, price_cents: 50_000_000 }],
  });
  const save = async (day: string) =>
    send<Schemas["PriceListDetailDto"]>(context, "POST", `${one}/price-lists`, { action_id: randomUUID(), ...(await listOf(day)) });
  await save(firstDay);
  // The one that waits can be removed, so only the account stands in the way.
  const waiting = await save(businessDate(30));
  const snapshot = () =>
    Promise.all([one, `${one}/price-lists`, `${one}/history`, "/developers"].map((path) => get<unknown>(context, path)));
  const before = await snapshot();
  const { catalog_version, version } = await get<Development>(context, one);
  const list = `${one}/price-lists/${waiting.id}`;
  const planPath = `${one}/floor-plans/${planId}`;

  const stranger = await newContext();
  await signUpOwner(stranger, "Bruno");
  const attempts: [string, string, unknown?][] = [
    ["GET", one],
    ["GET", `${one}/history`],
    ["GET", `${one}/price-lists`],
    ["GET", list],
    ["GET", `${list}/changes`],
    ["PATCH", one, { version, description: "Texto de outra conta" }],
    ["PUT", `/developers/${developer.id}`, { version: developer.version, name: "Nome de outra conta" }],
    ["POST", `${one}/floor-plans`, { action_id: randomUUID(), floor_plan: { ...floorPlan, name: "3 quartos" } }],
    ["PUT", planPath, { version: 1, floor_plan: { ...floorPlan, name: "3 quartos" } }],
    ["PUT", `${planPath}/availability`, { version: 1, availability: "unavailable" }],
    ["DELETE", `${planPath}?version=1`],
    ["POST", `${one}/price-lists`, { action_id: randomUUID(), ...(await listOf(businessDate(60))) }],
    ["PUT", list, await listOf(businessDate(60))],
    ["DELETE", `${list}?catalog_version=${catalog_version}`],
    ["DELETE", `${one}?version=${version}`],
  ];
  for (const [method, path, data] of attempts) {
    expect((await call(stranger, method, path, data)).status, `${method} ${path}`).toBe(404);
  }
  const lists = ["/developments", "/developments/places", "/developments/removed", "/developments/price-list-notices", "/developers"];
  for (const path of lists) expect(await get(stranger, path), path).toEqual([]);
  expect(await snapshot()).toEqual(before);

  const page = await stranger.newPage();
  await page.goto(`/imoveis/empreendimentos/${id}`);
  await expect(heading(page, "Não encontramos este empreendimento")).toBeVisible();
  await expect(page.getByText(name)).toHaveCount(0);

  // The same names are of nobody else: no question, and a developer of its own.
  expect((await register(stranger)).developer.id).not.toBe(developer.id);

  expect((await call(context, "DELETE", `${one}?version=${version}`)).status).toBeLessThan(300);
  expect((await call(stranger, "POST", `${one}/restoration`)).status).toBe(404);
  expect(await get(stranger, "/developments/removed")).toEqual([]);
  expect((await call(context, "GET", one)).status).toBe(404);
});
