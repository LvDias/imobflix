import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";
import type { BrowserContext } from "@playwright/test";
import { businessDate, formatDay } from "../components/shared/business-date";
import { button, call, expect, get, heading, newPhone, send, signUpOwner, test, type Schemas } from "./test";

test.describe.configure({ timeout: 180_000 });

type Contact = Schemas["ContactDto"];
type Deal = Schemas["DealDto"];
type Development = Schemas["DevelopmentDto"];

const two = "2 quartos com suíte";
const three = "3 quartos";
const notes = "Anotação interna da conta";

const register = (context: BrowserContext, name: string) =>
  send<Contact>(context, "POST", "/contacts", { name, whatsapp: newPhone() });
const readDeal = (context: BrowserContext, id: string) => get<Deal>(context, `/deals/${id}`);

async function openDeal(context: BrowserContext, contact: Contact, data: object = {}) {
  const body = { contact_id: contact.id, intent: "buy", ...data };
  return (await send<Schemas["SavedDealDto"]>(context, "POST", "/deals", body)).id;
}

async function priceList(context: BrowserContext, id: string, days: { starts_on: string; ends_on?: string }, cents: number[]) {
  const { catalog_version, floor_plans } = await get<Development>(context, `/developments/${id}`);
  const prices = [two, three].map((name, index) => ({
    floor_plan_id: floor_plans.find((plan) => plan.name === name)!.id,
    price_cents: cents[index],
  }));
  await send(context, "POST", `/developments/${id}/price-lists`, { action_id: randomUUID(), catalog_version, ...days, prices });
}

/** With two floor plans at R$ 500.000,00 and R$ 800.000,00. */
async function launch(context: BrowserContext, name: string, days: { starts_on: string; ends_on?: string }) {
  const { id, version } = await send<Development>(context, "POST", "/developments", {
    action_id: randomUUID(),
    name,
    developer_name: "Construtora Exemplo",
    category: "apartment",
    state: "GO",
    city: "Goiânia",
    district: "Setor Bueno",
  });
  await send(context, "PATCH", `/developments/${id}`, { version, private_notes: notes });
  for (const plan of [two, three]) {
    const floor_plan = { name: plan, category: "apartment", availability: "available" };
    await send(context, "POST", `/developments/${id}/floor-plans`, { action_id: randomUUID(), floor_plan });
  }
  await priceList(context, id, days, [50_000_000, 80_000_000]);
  const { floor_plans } = await get<Development>(context, `/developments/${id}`);
  const planId = (plan: string) => floor_plans.find((one) => one.name === plan)!.id;
  return { id, two: planId(two), three: planId(three) };
}

const inForce = { starts_on: businessDate(-40) };
const expired = { starts_on: businessDate(-60), ends_on: businessDate(-1) };

test("a deal is linked to a development, changes its floor plan, is unlinked and is exported", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  await page.emulateMedia({ reducedMotion: "reduce" });
  const bia = await register(context, "Bia Inventada");
  const davi = await register(context, "Davi Inventado");
  const palms = await launch(context, "Residencial Inventado", inForce);
  const garden = await launch(context, "Jardim Inventado", expired);
  const id = await openDeal(context, bia);

  const sheet = page.getByRole("dialog");
  const section = (title: string) => page.getByRole("region", { name: title, exact: true }).filter({ visible: true });
  const area = section("Imóvel e valores");
  const said = (message: string) => expect(page.getByText(message, { exact: true }).first()).toBeVisible();
  const link = sheet.getByRole("button", { name: "Ligar empreendimento" });
  const pick = async (development: string, plan: string) => {
    await sheet.getByRole("searchbox").fill(development);
    await sheet.getByRole("button", { name: new RegExp(`^${development}`) }).click();
    await sheet.getByRole("radio", { name: new RegExp(`^${plan}`) }).click();
  };

  await test.step("links it, and the empty value takes the price in force", async () => {
    await page.goto(`/negocios/${id}`);
    await button(page, "Ligar a um empreendimento").click();
    await pick("Residencial Inventado", two);
    await expect(sheet).toContainText("Valor: R$ 500.000,00");
    await link.click();
    await said("Empreendimento ligado ao negócio.");
    await expect(sheet).toHaveCount(0);
    await expect(heading(page, "Imóvel e valores", 2)).toBeFocused();
    await expect(area.getByRole("link", { name: "Residencial Inventado" })).toBeVisible();
    await expect(button(page, "Ligar a um imóvel")).toHaveCount(0);
    expect(await readDeal(context, id)).toMatchObject({
      property_title: `Residencial Inventado, ${two}`,
      development: "Residencial Inventado",
      floor_plan: two,
      property_use: "residential",
      property_type: "Apartamento",
      value_cents: 50_000_000,
      linked_development: {
        id: palms.id,
        developer_name: "Construtora Exemplo",
        is_removed: false,
        floor_plan: { id: palms.two, name: two, is_removed: false },
        current_price: { price_cents: 50_000_000, state: "in_force" },
      },
    });
  });

  await test.step("a new price list does not change the deal, which shows the price of today", async () => {
    const before = await readDeal(context, id);
    await priceList(context, palms.id, { starts_on: businessDate() }, [61_000_000, 90_000_000]);
    await page.reload();
    await expect(area).toContainText("Na tabela atual: R$ 610.000,00.");
    const after = await readDeal(context, id);
    expect(after).toMatchObject({ version: before.version, value_cents: 50_000_000, property_title: before.property_title });
  });

  await test.step("changes the floor plan, and keeps the value of the deal", async () => {
    await button(page, "Trocar o empreendimento ligado").click();
    await pick("Residencial Inventado", three);
    await expect(sheet).toContainText("O valor do negócio continua R$ 500.000,00. Na tabela, a planta está por R$ 900.000,00.");
    await link.click();
    await expect(sheet).toHaveCount(0);
    await expect(area.getByText(three, { exact: true }).first()).toBeVisible();
    expect(await readDeal(context, id)).toMatchObject({
      property_title: `Residencial Inventado, ${three}`,
      floor_plan: three,
      value_cents: 50_000_000,
      linked_development: { id: palms.id, floor_plan: { id: palms.three } },
    });
  });

  await test.step("leaves the floor plan for later, and chooses it alone", async () => {
    await button(page, "Trocar o empreendimento ligado").click();
    await pick("Residencial Inventado", "Ainda não sei");
    await expect(sheet).toContainText(`Planta: de “${three}” → para não informado`);
    await link.click();
    await expect(sheet).toHaveCount(0);
    await expect(area).toContainText("Planta não escolhida");
    const waiting = await readDeal(context, id);
    expect(waiting).toMatchObject({ property_title: "Residencial Inventado", linked_development: { id: palms.id } });
    expect(waiting.floor_plan ?? null).toBeNull();
    expect(waiting.linked_development?.floor_plan ?? null).toBeNull();

    await button(page, "Escolher planta").click();
    await sheet.getByRole("radio", { name: new RegExp(`^${two}`) }).click();
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(sheet).toHaveCount(0);
    await expect(area).not.toContainText("Planta não escolhida");
    expect(await readDeal(context, id)).toMatchObject({ floor_plan: two, linked_development: { floor_plan: { id: palms.two } } });
  });

  await test.step("unlinks it, and what was copied stays", async () => {
    await button(page, "Desligar o empreendimento").click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Desligar" }).click();
    await said("Empreendimento desligado.");
    await expect(button(page, "Ligar a um imóvel")).toBeVisible();
    await expect(button(page, "Ligar a um empreendimento")).toBeVisible();
    const deal = await readDeal(context, id);
    expect(deal.linked_development ?? null).toBeNull();
    expect(deal).toMatchObject({
      property_title: `Residencial Inventado, ${two}`,
      development: "Residencial Inventado",
      floor_plan: two,
      value_cents: 50_000_000,
    });
  });

  const create = async (development: string, value: string) => {
    await page.goto(`/imoveis/empreendimentos/${development}`);
    await button(page, `Criar negócio ${two}`).click();
    await sheet.getByRole("searchbox").fill("Bia");
    await sheet.getByRole("button", { name: /^Bia Inventada/ }).click();
    await sheet.getByRole("radio", { name: "Comprar" }).click();
    const field = sheet.getByLabel("Valor em reais (opcional)");
    await expect(field).toHaveValue(value);
    if (!value) {
      await expect(field).toHaveAccessibleDescription(
        `O valor não foi preenchido: a tabela venceu em ${formatDay(expired.ends_on)}. O último preço era R$ 500.000,00.`,
      );
    }
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(page).toHaveURL(/\/negocios\/[0-9a-f-]{36}$/);
    await expect(heading(page, bia.name)).toBeVisible();
    return page.url().split("/").at(-1)!;
  };

  await test.step("creates a deal from the floor plan, which the development lists", async () => {
    const created = await create(palms.id, "610.000,00");
    expect(await readDeal(context, created)).toMatchObject({
      property_title: `Residencial Inventado, ${two}`,
      value_cents: 61_000_000,
      linked_development: { id: palms.id, floor_plan: { id: palms.two } },
    });
    await page.goto(`/imoveis/empreendimentos/${palms.id}`);
    const rows = section("Negócios").getByRole("listitem");
    // The one that was unlinked is not of the development any more.
    await expect(rows).toHaveCount(1);
    await expect(rows).toContainText(bia.name);
    await expect(rows).toContainText(two);
  });

  await test.step("creates one from an expired price list, without a value", async () => {
    const created = await create(garden.id, "");
    const deal = await readDeal(context, created);
    expect(deal.value_cents ?? null).toBeNull();
    expect(deal.linked_development?.current_price).toMatchObject({ price_cents: 50_000_000, state: "expired", ends_on: expired.ends_on });
    await expect(area).toContainText(`Na última tabela: R$ 500.000,00, vencida em ${formatDay(expired.ends_on)}.`);
  });

  await test.step("the export of the customer has the development and the floor plan of each deal", async () => {
    const other = await openDeal(context, davi, { development_id: garden.id, floor_plan_id: garden.three });
    await page.goto(`/clientes/${bia.id}`);
    await section("Dados e privacidade").getByRole("button", { name: "Exportar dados", exact: true }).click();
    await expect(sheet).toContainText("Os negócios vão com o empreendimento, a planta, a unidade e as reservas deles.");
    const waiting = page.waitForEvent("download");
    await sheet.getByRole("button", { name: "Baixar arquivo" }).click();
    const text = await readFile(await (await waiting).path(), "utf8");
    const { deals } = JSON.parse(text) as Schemas["ContactExportDto"];
    expect(deals.map(({ development, floor_plan }) => `${development}, ${floor_plan}`).toSorted()).toEqual([
      `Jardim Inventado, ${two}`,
      `Residencial Inventado, ${two}`,
      `Residencial Inventado, ${two}`,
    ]);
    for (const secret of [notes, davi.name, other]) expect(text).not.toContain(secret);
  });
});

test("the link refuses what is not of the account, and comes back with the development", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const bia = await register(context, "Bia Inventada");
  const palms = await launch(context, "Residencial Inventado", inForce);
  const garden = await launch(context, "Jardim Inventado", expired);
  const flat = await send<Schemas["PropertyDto"]>(context, "POST", "/properties", {
    action_id: randomUUID(),
    purpose: "sale",
    category: "apartment",
    state: "GO",
    city: "Goiânia",
    district: "Setor Bueno",
  });

  const stranger = await newContext();
  await signUpOwner(stranger, "Bruno");
  const foreign = await launch(stranger, "Torre de Outra Conta", inForce);

  const id = await openDeal(context, bia);
  const patch = async (data: object) => {
    const { version } = await readDeal(context, id);
    return call<Schemas["ErrorBody"]>(context, "PATCH", `/deals/${id}`, { version, ...data });
  };

  await test.step("refuses each wrong link, and nothing changes", async () => {
    const before = await readDeal(context, id);
    const wrong: Record<string, object> = {
      "a property and a development": { property_id: flat.id, development_id: palms.id },
      "a development of another account": { development_id: foreign.id },
      "a floor plan of another account": { development_id: palms.id, floor_plan_id: foreign.two },
      "a floor plan of another development": { development_id: palms.id, floor_plan_id: garden.two },
      "a floor plan alone": { floor_plan_id: palms.two },
    };
    for (const [what, data] of Object.entries(wrong)) {
      const changed = await patch(data);
      expect(changed.status, what).toBe(422);
      expect(JSON.stringify(changed.body), what).not.toContain("Torre de Outra Conta");
      expect((await call(context, "POST", "/deals", { contact_id: bia.id, intent: "buy", ...data })).status, what).toBe(422);
    }
    expect(await readDeal(context, id)).toEqual(before);
    expect(await get(context, `/deals?contact_id=${bia.id}`)).toHaveLength(1);
  });

  await test.step("a price of an expired list is not copied", async () => {
    expect((await patch({ development_id: garden.id, floor_plan_id: garden.two })).status).toBe(200);
    expect((await readDeal(context, id)).value_cents ?? null).toBeNull();
  });

  await test.step("changes to a development only without the property, and the other way round", async () => {
    expect((await patch({ property_id: flat.id })).status).toBe(422);
    expect((await patch({ development_id: null, property_id: flat.id })).status).toBe(200);
    expect((await patch({ development_id: palms.id, floor_plan_id: palms.two })).status).toBe(422);
    expect((await patch({ property_id: null, development_id: palms.id, floor_plan_id: palms.two })).status).toBe(200);
    const deal = await readDeal(context, id);
    expect(deal.linked_property ?? null).toBeNull();
    expect(deal).toMatchObject({ value_cents: 50_000_000, linked_development: { id: palms.id, floor_plan: { id: palms.two } } });
  });

  await test.step("the deals of a development are only of its account", async () => {
    const path = `/deals?development_id=${palms.id}`;
    expect((await get<Schemas["DealCardDto"][]>(context, path)).map((deal) => [deal.id, deal.linked_floor_plan_id])).toEqual([
      [id, palms.two],
    ]);
    expect(await get(stranger, path)).toEqual([]);
  });

  await test.step("the copy stays when the development is removed, and the link returns with it", async () => {
    const before = await readDeal(context, id);
    const one = `/developments/${palms.id}`;
    const { version } = await get<Development>(context, one);
    expect((await call(context, "DELETE", `${one}?version=${version}`)).status).toBeLessThan(300);
    const { property_title, development, floor_plan, value_cents } = before;
    expect(await readDeal(context, id)).toMatchObject({
      property_title,
      development,
      floor_plan,
      value_cents,
      linked_development: { id: palms.id, is_removed: true },
    });
    await send(context, "POST", `${one}/restoration`);
    expect((await readDeal(context, id)).linked_development).toEqual(before.linked_development);
  });
});
