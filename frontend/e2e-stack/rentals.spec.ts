import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";
import type { BrowserContext, Page } from "@playwright/test";
import { businessDate, formatDay } from "../components/shared/business-date";
import { address, choose, expectOpens, picture, statuses } from "./files";
import { openAll } from "../e2e/record-rows";
import { call, expect, get, newPhone, region, send, signUpOwner, test, type Schemas } from "./test";

type Property = Schemas["PropertyDto"];
type Rental = Schemas["PropertyRentalDto"];

test.describe.configure({ timeout: 180_000 });

/** The first day of a month, so many away from this one. */
function firstOf(months: number) {
  const [year, month] = businessDate().split("-").map(Number);
  return new Date(Date.UTC(year, month - 1 + months, 1)).toISOString().slice(0, 10);
}

const register = (context: BrowserContext, name: string) =>
  send<Schemas["ContactDto"]>(context, "POST", "/contacts", { name, whatsapp: newPhone() });

async function registerForRent(context: BrowserContext) {
  const owner = await register(context, "Olga Inventada");
  const { id, version } = await send<Property>(context, "POST", "/properties", {
    action_id: randomUUID(), purpose: "rent", category: "house", state: "GO", city: "Goiânia", district: "Centro", rent_cents: 250_000,
  });
  await send(context, "PUT", `/properties/${id}/owners`, { version, contact_ids: [owner.id] });
  return { owner, property: await get<Property>(context, `/properties/${id}`) };
}

const rentals = (context: BrowserContext, id: string) => get<Rental[]>(context, `/properties/${id}/rentals`);
const status = async (context: BrowserContext, id: string) => (await get<Property>(context, `/properties/${id}`)).status;

async function sendContract(page: Page, file: ReturnType<typeof picture>) {
  const files = region(page, "Locação").getByRole("group", { name: "Arquivos da locação" });
  await expect(files.getByText("Falta o contrato assinado.")).toBeVisible();
  await files.getByLabel("Tipo do documento").selectOption("Contrato");
  await choose(page, files.getByRole("button", { name: "Escolher arquivo" }), file);
  await expect(files.getByText("Arquivo enviado.")).toBeVisible();
  await expect(files.getByText("Falta o contrato assinado.")).toHaveCount(0);
  return files.getByRole("button", { name: `Abrir ${file.name} (nova aba)` });
}

test("a rental is registered with a new tenant and its contract, adjusted, ended with a penalty, and each step is undone", async ({
  page,
  context,
}) => {
  await signUpOwner(context, "Ana");
  const { owner, property } = await registerForRent(context);
  const tenant = { name: "Tomás Inventado", whatsapp: newPhone() };
  // 12 of the 30 months have gone by.
  const [start, thisMonth, end] = [firstOf(-12), firstOf(0), firstOf(18)];
  const section = region(page, "Locação");
  const dialog = (name: string) => page.getByRole("dialog", { name });
  await page.goto(`/imoveis/${property.id}`);
  await openAll(page);

  await test.step("registers it, with a tenant who was not in Clientes", async () => {
    await section.getByRole("button", { name: "Registrar locação" }).click();
    const form = dialog("Registrar locação");
    await form.getByRole("radio", { name: "Residencial" }).click();
    await form.getByLabel("Início").fill(start);
    await form.getByRole("radio", { name: "Tem data para acabar" }).click();
    await form.getByLabel("Fim", { exact: true }).fill(end);
    await form.getByRole("button", { name: "Continuar" }).click();
    await expect(form.getByRole("checkbox", { name: owner.name })).toBeChecked();
    await form.getByRole("button", { name: "Cadastrar novo cliente" }).click();
    await form.getByLabel("Nome", { exact: true }).fill(tenant.name);
    await form.getByLabel("WhatsApp", { exact: true }).fill(tenant.whatsapp);
    await form.getByRole("button", { name: "Cadastrar e incluir" }).click();
    await expect(form.getByRole("button", { name: /^Tirar.*Tomás Inventado$/ })).toBeVisible();
    await form.getByRole("button", { name: "Continuar" }).click();
    await expect(form.getByLabel("Aluguel por mês")).toHaveValue("2.500,00");
    await form.getByLabel("Dia do vencimento").fill("10");
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByRole("radio", { name: "Não", exact: true }).click();
    await form.getByRole("button", { name: "Registrar locação" }).click();
    await expect(page.getByText("Locação registrada.").first()).toBeVisible();
    await expect(form).toBeHidden();
    await expect(section.getByText("Em vigor", { exact: true })).toBeVisible();
    await expect(section.getByRole("link", { name: tenant.name })).toBeVisible();
    expect(await status(context, property.id)).toBe("rented");
  });

  await test.step("sends the contract and opens it", async () => {
    const contract = picture("contrato-inventado.png");
    await expectOpens(page, await sendContract(page, contract), contract);
  });

  await test.step("adjusts the rent and undoes it", async () => {
    await section.getByRole("button", { name: /^Reajustar/ }).click();
    const form = dialog("Reajustar aluguel");
    await form.getByRole("radio", { name: "Porcentagem" }).click();
    await form.getByLabel("Reajuste (%)").fill("4,82");
    await form.getByLabel("Vale a partir de").fill(thisMonth);
    await expect(form.getByText("De R$ 2.500,00 para R$ 2.620,50 por mês.")).toBeVisible();
    await form.getByRole("button", { name: "Salvar reajuste" }).click();
    await expect(page.getByText("Aluguel reajustado para R$ 2.620,50.").first()).toBeVisible();
    await expect(form).toBeHidden();
    await expect(section.getByText("R$ 2.620,50 por mês")).toBeVisible();
    expect((await rentals(context, property.id))[0].rent_cents).toBe(262_050);

    await section.getByRole("button", { name: /^Mais ações da locação/ }).click();
    await section.getByRole("button", { name: /^Alterações/ }).click();
    await section.getByRole("button", { name: "Desfazer reajuste" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Desfazer", exact: true }).click();
    await expect(page.getByText("Reajuste desfeito. O aluguel voltou para R$ 2.500,00.").first()).toBeVisible();
    await expect(section.getByText("R$ 2.500,00 por mês")).toBeVisible();
    expect((await rentals(context, property.id))[0].rent_cents).toBe(250_000);
  });

  await test.step("ends it with the penalty of the 18 months left, and undoes it", async () => {
    await section.getByRole("button", { name: /^Encerrar/ }).click();
    const form = dialog("Encerrar locação");
    await form.getByLabel("Data do encerramento").fill(thisMonth);
    await form.getByLabel("Multa combinada (opcional)").fill("7500");
    await expect(form.getByText("Multa pelo tempo que falta: R$ 4.500,00")).toBeVisible();
    await expect(form.getByText("R$ 7.500,00 × 18 meses que faltam ÷ 30 meses de contrato.")).toBeVisible();
    await form.getByRole("button", { name: "Encerrar locação" }).click();
    await expect(form).toBeHidden();
    await expect(section.getByText(`Locação encerrada em ${formatDay(thisMonth)}.`)).toBeVisible();
    const [ended] = await rentals(context, property.id);
    expect(ended).toMatchObject({ state: "ended", ending: { agreed_penalty_cents: 750_000, penalty_cents: 450_000 } });
    expect(await status(context, property.id)).toBe("off_market");

    await section.getByRole("button", { name: "Desfazer encerramento" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Desfazer", exact: true }).click();
    await expect(page.getByText("Encerramento desfeito. A locação está em vigor.").first()).toBeVisible();
    await expect(section.getByText("Em vigor", { exact: true })).toBeVisible();
    expect(await status(context, property.id)).toBe("rented");
  });
});

test("a rental whose end passed is renewed, holds its tenant, is exported without the texts and leaves with its file", async ({
  page,
  context,
}) => {
  await signUpOwner(context, "Ana");
  const { owner, property } = await registerForRent(context);
  const tenant = await register(context, "Tomás Inventado");
  const [index, reason] = ["Índice da Olga", "A Olga pediu a casa"];
  const path = `/properties/${property.id}/rentals`;
  const terms = {
    kind: "residential", starts_on: firstOf(-12), ends_on: businessDate(-1), landlord_ids: [owner.id], tenant_ids: [tenant.id],
    rent_cents: 250_000, due_day: 10, adjustment_index: index,
  } satisfies Schemas["PropertyRentalTerms"];
  await send(context, "POST", `${path}?action_id=${randomUUID()}`, { property_version: property.version, terms });
  const section = region(page, "Locação");
  const contract = picture("contrato-inventado.png");
  await page.goto(`/imoveis/${property.id}`);
  await openAll(page);
  await sendContract(page, contract);

  await test.step("renews it from the alert at the top", async () => {
    const alert = page.getByRole("note").filter({ hasText: `O prazo da locação terminou em ${formatDay(terms.ends_on)}.` });
    await alert.getByRole("button", { name: "Renovar" }).click();
    const form = page.getByRole("dialog", { name: "Renovar locação" });
    const end = firstOf(12);
    await form.getByLabel("Novo fim").fill(end);
    await form.getByRole("button", { name: "Renovar" }).click();
    await expect(page.getByText(`Locação renovada até ${formatDay(end)}.`).first()).toBeVisible();
    await expect(alert).toHaveCount(0);
    await expect(section.getByText("Em vigor", { exact: true })).toBeVisible();
  });

  const privacy = async (action: string) => {
    await page.goto(`/clientes/${tenant.id}`);
    await region(page, "Dados e privacidade").getByRole("button", { name: action, exact: true }).click();
    return page.getByRole("dialog");
  };

  await test.step("does not anonymize the tenant while it is in force", async () => {
    const sheet = await privacy("Anonimizar");
    await expect(sheet.getByText(`Esta pessoa está na locação em vigor do imóvel ${property.code}. Encerre a locação antes.`)).toBeVisible();
    await expect(sheet.getByRole("textbox")).toHaveCount(0);
    expect((await call(context, "POST", `/contacts/${tenant.id}/anonymize`, { name: tenant.name })).status).toBe(409);
    expect((await get<Schemas["ContactDto"]>(context, `/contacts/${tenant.id}`)).name).toBe(tenant.name);
  });

  const [{ id, version }] = await rentals(context, property.id);
  await send(context, "POST", `${path}/${id}/ending`, { version, ended_on: businessDate(), reason });

  await test.step("exports it without the index and the reason, and says where to read them", async () => {
    const sheet = await privacy("Exportar dados");
    const [download] = await Promise.all([
      page.waitForEvent("download"),
      sheet.getByRole("button", { name: "Baixar arquivo" }).click(),
    ]);
    const text = await readFile(await download.path(), "utf8");
    const data = JSON.parse(text) as Schemas["ContactExportDto"];
    expect(data.rentals).toEqual([
      expect.objectContaining({ property_code: property.code, roles: ["tenant"], has_adjustment_index: true, has_ending_reason: true }),
    ]);
    for (const other of [owner.name, owner.whatsapp, index, reason]) expect(text).not.toContain(other);
    await expect(sheet.getByText(`Confira em ${property.code} e entregue à parte o que for desta pessoa.`)).toBeVisible();
  });

  await test.step("deletes the record, and the file leaves the storage", async () => {
    const [{ id: fileId }] = await get<Schemas["PropertyRentalFileDto"][]>(context, `${path}/${id}/files`);
    const file = `${path}/${id}/files/${fileId}`;
    const stored = await address(context, file);
    expect(await statuses(page.request, [stored])).toEqual([200]);
    await page.goto(`/imoveis/${property.id}`);
    await openAll(page);
    await section.getByRole("button", { name: "Locações anteriores (1)" }).click();
    await section.getByRole("button", { name: /^Mais ações da locação/ }).click();
    await section.getByRole("button", { name: /^Excluir registro/ }).click();
    const question = page.getByRole("alertdialog", { name: "Excluir o registro desta locação?" });
    await expect(question.getByText(`Contrato: ${contract.name}`)).toBeVisible();
    await question.getByRole("button", { name: "Excluir registro" }).click();
    await expect(page.getByText("Registro da locação excluído.").first()).toBeVisible();
    await expect(section.getByText("Nenhuma locação registrada.")).toBeVisible();
    expect(await rentals(context, property.id)).toEqual([]);
    await expect.poll(() => statuses(page.request, [stored])).toEqual([404]);
    expect((await call(context, "POST", `${file}/reveals`)).status).toBe(404);
  });
});
