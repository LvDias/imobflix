import { randomUUID } from "node:crypto";
import { openAll } from "../e2e/record-rows";
import { call, expect, get, newPhone, region, send, signUpOwner, test, type Schemas } from "./test";

test.describe.configure({ timeout: 240_000 });

test("what a customer looks for meets the property on both sides, until it is on hold, and no other account sees it", async ({
  page,
  context,
  newContext,
}) => {
  await signUpOwner(context, "Ana");
  const bia = await send<Schemas["ContactDto"]>(context, "POST", "/contacts", { name: "Bia Inventada", whatsapp: newPhone() });
  const house = await send<Schemas["PropertyDto"]>(context, "POST", "/properties", {
    action_id: randomUUID(),
    belongs_to: "captor",
    title: "Casa Procurada",
    purpose: "sale",
    category: "house",
    state: "GO",
    city: "Goiânia",
    district: "Setor Inventado",
    sale_price_cents: 48_000_000,
  } satisfies Schemas["RegisterPropertyBody"]);
  const matching = region(page, "Imóveis que combinam");
  const looking = region(page, "Quem procura um imóvel como este");

  await test.step("written down in the customer, which brings the property and the reasons", async () => {
    await page.goto(`/clientes/${bia.id}`);
    await region(page, "O que procura").getByRole("button", { name: "Preencher o que procura" }).click();
    const sheet = page.getByRole("dialog", { name: "O que procura" });
    await sheet.getByRole("radio", { name: "Comprar" }).click();
    await sheet.getByRole("combobox", { name: "Cidade" }).fill("goiania");
    await sheet.getByRole("combobox", { name: "Estado" }).fill("GO");
    await sheet.getByRole("textbox", { name: "Bairros" }).fill("setor inventado");
    await sheet.getByRole("button", { name: "Tipos de imóvel" }).click();
    await sheet.getByRole("checkbox", { name: "Casa", exact: true }).click();
    await sheet.getByLabel("Preço até").fill("500000");
    await sheet.getByRole("button", { name: "Salvar", exact: true }).click();
    await expect(sheet).toBeHidden();
    await expect(matching.getByRole("link", { name: "Casa Procurada" })).toBeVisible();
    await expect(matching.getByText("Bairro: Setor Inventado")).toBeVisible();
  });

  await test.step("and the property brings the customer", async () => {
    await matching.getByRole("link", { name: "Casa Procurada" }).click();
    await openAll(page);
    await expect(looking.getByRole("link", { name: "Bia Inventada" })).toHaveAttribute("href", `/clientes/${bia.id}`);
    await expect(looking.getByText("Pode pagar até R$ 500.000,00")).toBeVisible();
  });

  await test.step("another account reaches neither", async () => {
    const other = await newContext();
    await signUpOwner(other, "Caio");
    for (const path of [
      `/contacts/${bia.id}/property-search`,
      `/contacts/${bia.id}/matching-properties`,
      `/properties/${house.id}/matching-contacts`,
    ]) {
      expect((await call(other, "GET", path)).status).toBe(404);
    }
  });

  await test.step("on hold, it leaves both lists", async () => {
    await send(context, "PUT", `/properties/${house.id}/status`, { status: "reserved", version: house.version });
    await page.reload();
    await openAll(page);
    await expect(looking.getByText(/^Este imóvel não está disponível\./)).toBeVisible();
    await expect(looking.getByRole("link")).toHaveCount(0);
    expect(await get(context, `/contacts/${bia.id}/matching-properties`)).toEqual([]);
  });
});
