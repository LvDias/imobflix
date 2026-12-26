import type { BrowserContext } from "@playwright/test";
import { openAll } from "../e2e/record-rows";
import { newCpf, storeAgencyProperty } from "./stack";
import { address, button, call, expect, get, heading, joinAccount, newPhone, region, send, signUpAgency, test, type Schemas } from "./test";

type Property = Schemas["PropertyDto"];

test.describe.configure({ timeout: 240_000 });
// A skipped case proves nothing, so a stack without one of them fails here.
test.beforeAll(() => {
  const switches = ["DEPARTURES_ENABLED", "DEPARTURE_PACKAGES_ENABLED", "AGENCY_PROPERTIES_ENABLED"];
  const off = switches.filter((name) => process.env[name] !== "true");
  if (off.length > 0) throw new Error(`${off.join(" and ")} must be true here and in the stack, as \`make e2e-stack\` does`);
});

const street = "Rua Inventada do Segredo";
const notes = "A chave fica com a vizinha.";
const going = { code: "IM-0001", title: "Casa que vai" };
const staying = { code: "IM-0002", title: "Casa da imobiliária" };
const waiting = { code: "IM-0003", title: "Casa que espera" };

/** With everything that a closing asks of a customer. */
const register = (by: BrowserContext, name: string, ownership: Schemas["ChosenOwnershipDto"]) =>
  send<Schemas["ContactDto"]>(by, "POST", "/contacts", {
    name,
    whatsapp: newPhone(),
    ownership,
    document: { type: "cpf", value: newCpf() },
    rg: "1234567",
    ...address,
  });

const titles = async (by: BrowserContext) =>
  (await get<Schemas["PropertySummaryDto"][]>(by, "/properties?status=all")).map(({ title }) => title).sort();

test("a broker leaves with their properties: one goes, one waits for a held deal and the one of the agency gets another captor", async ({
  context,
  newContext,
}) => {
  const owner = await signUpAgency(context, "Ana");
  const [bruno, caio] = [await newContext(), await newContext()];
  const broker = await joinAccount(context, bruno, "Bruno", "broker");
  const colleague = await joinAccount(context, caio, "Caio", "broker");
  const workspace = (await get<Schemas["CurrentUserDto"]>(context, "/me")).workspace!.id;
  const members = await get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
  const captor = members.find(({ name }) => name === broker.name)!.id;

  const free = await register(bruno, "Bia Inventada", "me");
  const held = await register(bruno, "Lia Inventada", "me");
  const ofAgency = await register(context, "Olga Inventada", "agency");
  const store = (number: number, belongs_to: "agency" | "captor", title: string, contact: { id: string }) =>
    storeAgencyProperty(workspace, number, { belongs_to, captor, owner: contact.id, title, street, notes });
  const goes = store(1, "captor", going.title, free);
  const stays = store(2, "agency", staying.title, ofAgency);
  const waits = store(3, "captor", waiting.title, held);
  // A proposal keeps the deal, its customer and what she owns in the agency when the broker leaves.
  const deal = (await send<{ id: string }>(bruno, "POST", "/deals", { contact_id: held.id, intent: "buy", property_title: "Casa nova da Lia" })).id;
  await send(bruno, "POST", "/activities", {
    deal_id: deal,
    kind: "proposal",
    occurred_at: new Date().toISOString(),
    text: "Proposta inventada",
  });

  const open = await bruno.newPage();
  await open.goto(`/imoveis/${goes}`);
  await expect(heading(open, going.title)).toBeVisible();
  const page = await bruno.newPage();

  await test.step("the preview says what goes, what waits and what stays", async () => {
    await page.goto("/configuracoes/membros/sair");
    for (const [name, { code, title }] of [
      ["Imóveis que vão com você", going],
      ["Imóveis que esperam", waiting],
      ["Imóveis que ficam", staying],
    ] as const) {
      const group = region(page, name);
      await group.getByRole("button", { expanded: false }).click();
      await expect(group.getByRole("listitem")).toHaveCount(1);
      await expect(group.getByRole("heading", { name: title, exact: true })).toBeVisible();
      await expect(group).toContainText(code);
    }
    const main = page.getByRole("main");
    await expect(main).toContainText("1 imóvel em que você é captador");
    await expect(main).toContainText("As anotações internas dos imóveis ficam na imobiliária.");
  });

  await test.step("the last step says it again, and the broker leaves", async () => {
    await button(page, "Sair da imobiliária").click();
    const sheet = page.getByRole("dialog", { name: `Sair de ${owner.account}?` });
    await expect(sheet).toContainText("Vai com você 1 imóvel.");
    await expect(sheet).toContainText("Espera a retenção acabar 1 imóvel.");
    await sheet.getByLabel("Senha atual", { exact: true }).fill(broker.password);
    await sheet.getByRole("button", { name: "Sair da imobiliária", exact: true }).click();
    await expect(heading(page, `Sua saída de ${owner.account}`)).toBeVisible();
  });
  const departure = new URL(page.url()).pathname.split("/").at(-1);

  await test.step("the record of who left has only the codes", async () => {
    const own = region(page, "Seus imóveis");
    await expect(own.getByRole("listitem")).toHaveText([
      `${going.code}: ainda não chegou`,
      `${waiting.code}: espera um negócio retido terminar`,
    ]);
    for (const { title } of [going, staying, waiting]) await expect(page.getByRole("main")).not.toContainText(title);
  });

  const opensNothing = async () => {
    expect((await get<Schemas["CurrentUserDto"]>(bruno, "/me")).workspace).toBeNull();
    const paths = [goes, stays, waits].flatMap((id) => ["", "/overview", "/owners", "/history"].map((part) => `/properties/${id}${part}`));
    for (const path of [...paths, "/properties?status=all", `/contacts/${free.id}`, `/contacts/${held.id}`, `/deals/${deal}`]) {
      expect([403, 404], path).toContain((await call(bruno, "GET", path)).status);
    }
  };

  await test.step("who left opens nothing, not even the page that was already open", async () => {
    await opensNothing();
    await expect(async () => {
      const shown = await open.content();
      for (const secret of [going.title, street, notes]) expect(shown).not.toContain(secret);
    }).toPass();
  });

  const ofAna = await context.newPage();
  const record = region(ofAna, "Imóveis");

  await test.step("the agency keeps two, and nobody changes the one that waits", async () => {
    expect(await titles(context)).toEqual([staying.title, waiting.title].sort());
    expect((await call(context, "GET", `/properties/${goes}`)).status).toBe(404);
    const { version, listing } = await get<Property>(context, `/properties/${waits}`);
    expect(listing).toMatchObject({ belongs_to: "captor", can_edit: false });
    expect((await call(context, "PATCH", `/properties/${waits}`, { version, sale_price_cents: 100 })).status).toBeGreaterThanOrEqual(400);
    expect((await get<Property>(context, `/properties/${waits}`)).version).toBe(version);

    await ofAna.goto(`/configuracoes/membros/saidas/${departure}`);
    await expect(record.getByRole("listitem")).toHaveText([
      `${going.code}: saiu da imobiliária`,
      `${waiting.code}: espera um negócio retido terminar`,
    ]);
  });

  await test.step("the owner of the agency finds the one without a captor and chooses another", async () => {
    await record.getByRole("link", { name: "Ver imóveis sem captador" }).click();
    await expect(ofAna).toHaveURL(/\/imoveis\?.*captador=ninguem/);
    const list = ofAna.getByRole("main");
    await expect(list.getByRole("link", { name: staying.title }).filter({ visible: true })).toBeVisible();
    for (const { title } of [going, waiting]) await expect(list.getByRole("link", { name: title })).toHaveCount(0);
    await list.getByRole("link", { name: staying.title }).filter({ visible: true }).click();
    await expect(heading(ofAna, staying.title)).toBeVisible();
    await openAll(ofAna);

    await button(ofAna, "Escolher captador").click();
    const form = ofAna.getByRole("dialog", { name: "Escolher captador" });
    await expect(form.getByRole("radio", { name: colleague.name })).toBeVisible();
    await expect(form.getByRole("radio", { name: broker.name })).toHaveCount(0);
    await form.getByRole("radio", { name: colleague.name }).click();
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(ofAna.getByText("Captador alterado.").first()).toBeVisible();
    await expect(form).toBeHidden();
    await expect(region(ofAna, "Captação")).toContainText(colleague.name);
    expect((await get<Property>(caio, `/properties/${stays}`)).listing).toMatchObject({ is_captor: true, can_edit: true });
    expect((await call(caio, "GET", `/properties/${waits}/overview`)).status).toBe(404);
  });

  await test.step("closing the held deal warns that a property leaves too", async () => {
    await ofAna.goto(`/negocios/${deal}`);
    await button(ofAna, /^Fechar negócio/).first().click();
    const sheet = ofAna.getByRole("dialog");
    await expect(sheet).toContainText("Um imóvel do corretor também sai da imobiliária.");
    await expect(sheet).toContainText("O imóvel não volta.");
    await sheet.getByLabel("Valor de venda em reais").fill("350.000,00");
    await sheet.getByLabel("Honorários em %").fill("2,6");
    await sheet.getByRole("button", { name: "Fechar negócio" }).click();
    await expect(ofAna.getByText(/^Negócio fechado\..*Um imóvel do corretor também saiu da imobiliária\./).first()).toBeVisible();
  });

  await test.step("now it left, and only the one of the agency stays", async () => {
    expect(await titles(context)).toEqual([staying.title]);
    expect((await call(context, "GET", `/properties/${waits}`)).status).toBe(404);
    expect((await call(context, "GET", `/contacts/${held.id}`)).status).toBe(404);
    await ofAna.goto(`/configuracoes/membros/saidas/${departure}`);
    await expect(record.getByRole("listitem")).toHaveText([going, waiting].map(({ code }) => `${code}: saiu da imobiliária`));
    await page.reload();
    await expect(region(page, "Seus imóveis").getByRole("listitem")).toHaveText(
      [going, waiting].map(({ code }) => `${code}: ainda não chegou`),
    );
    await opensNothing();
  });
});
