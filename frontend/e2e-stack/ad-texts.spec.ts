import { randomUUID } from "node:crypto";
import { button, call, expect, get, region, send, signUpOwner, test, type Schemas } from "./test";
import { webUrl } from "./stack";

test.describe.configure({ timeout: 120_000 });

test("a text of the ad is written, copied and warned after the price changes, and another account never reaches it", async ({
  page,
  context,
  newContext,
}) => {
  await signUpOwner(context, "Ana");
  const flat = await send<Schemas["PropertyDto"]>(context, "POST", "/properties", {
    action_id: randomUUID(),
    purpose: "sale",
    category: "apartment",
    state: "GO",
    city: "Goiânia",
    district: "Setor Inventado",
    sale_price_cents: 65_000_000,
  } satisfies Schemas["RegisterPropertyBody"]);
  const texts = `/properties/${flat.id}/ad-texts`;
  const row = region(page, "Textos do anúncio");
  const changed = row.getByText("O imóvel mudou depois deste texto. Confira antes de copiar.");
  const oldPrice = row.getByText(/^Cita um valor que não está na ficha do imóvel: “R\$ 650\.000,00”\./);
  let copied = "";

  await test.step("written from the data of the property, and copied as it was saved", async () => {
    await page.goto(`/imoveis/${flat.id}#textos-do-anuncio`);
    await button(page, "Criar texto para Portal").click();
    const form = page.getByRole("dialog", { name: "Texto do anúncio: Portal" });
    const field = form.getByRole("textbox", { name: "Texto para Portal" });
    await expect(field).toHaveValue(/Venda: R\$ 650\.000,00\./);
    await field.press("ControlOrMeta+End");
    await field.pressSequentially(" Sol da manhã.");
    await form.getByRole("button", { name: "Salvar" }).click();
    // The profile of Ana has no CRECI.
    await expect(page.getByText("Texto salvo. Confira os avisos antes de copiar.")).toBeVisible();
    await expect(row.getByText(/^Falta o número do seu CRECI\./)).toBeVisible();
    await expect(oldPrice).toHaveCount(0);

    await context.grantPermissions(["clipboard-read", "clipboard-write"], { origin: webUrl });
    await button(page, "Copiar texto do portal").click();
    await expect(button(page, "Copiado")).toBeVisible();
    copied = await page.evaluate(() => navigator.clipboard.readText());
    const { texts: saved } = await get<Schemas["PropertyAdTextsDto"]>(context, texts);
    expect(saved).toMatchObject([{ channel: "portal", text: copied, version: 1, has_changed_property: false }]);
    expect(copied).toMatch(/ Sol da manhã\.$/);
  });

  await test.step("the price changes, and the text says so until it is checked", async () => {
    const { version } = await get<Schemas["PropertyDto"]>(context, `/properties/${flat.id}`);
    await send(context, "PATCH", `/properties/${flat.id}`, { version, sale_price_cents: 70_000_000 });
    await page.reload();
    await expect(changed).toBeVisible();
    await expect(oldPrice).toBeVisible();
    await expect(button(page, "Copiar texto do portal")).toBeVisible();

    await button(page, "Editar texto: Portal").click();
    const form = page.getByRole("dialog", { name: "Texto do anúncio: Portal" });
    await form.getByRole("button", { name: "Começar de novo com os dados do imóvel" }).click();
    await expect(form.getByRole("textbox")).toHaveValue(/Venda: R\$ 700\.000,00\./);
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(form).toBeHidden();
    await expect(changed).toHaveCount(0);
    await expect(oldPrice).toHaveCount(0);
  });

  await test.step("another account neither reads nor writes it", async () => {
    const before = await get<Schemas["PropertyAdTextsDto"]>(context, texts);
    const other = await newContext();
    await signUpOwner(other, "Caio");
    expect((await call(other, "GET", texts)).status).toBe(404);
    const body = { version: 2, source_hash: before.source_hash, text: "Texto do Caio" };
    expect((await call(other, "PUT", `${texts}/portal`, body)).status).toBe(404);
    expect((await call(other, "DELETE", `${texts}/portal?version=2`)).status).toBe(404);
    expect(await get<Schemas["PropertyAdTextsDto"]>(context, texts)).toEqual(before);
  });

  await test.step("removed after the question", async () => {
    await button(page, "Apagar texto de Portal").click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Apagar texto" }).click();
    await expect(page.getByText("Texto apagado.")).toBeVisible();
    await expect(button(page, "Criar texto para Portal")).toBeVisible();
    expect((await get<Schemas["PropertyAdTextsDto"]>(context, texts)).texts).toEqual([]);
  });
});
