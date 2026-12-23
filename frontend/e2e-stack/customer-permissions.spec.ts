import type { BrowserContext, Page } from "@playwright/test";
import { newCpf } from "./stack";
import {
  address,
  button,
  call,
  expect,
  get,
  heading,
  holdOver,
  joinAccount,
  newPhone,
  openBoard,
  region,
  send,
  signUpOwner,
  test,
  type Schemas,
} from "./test";

type Deal = Schemas["DealDto"];
type Contact = Schemas["ContactDto"];

const bia = "Bia Inventada";
const refusal = "Só quem cuida do fechamento pode fechar negócios. Peça ao titular da conta.";

/** A deal of the owner with a fee and nothing missing, so only the role can stop a closing. */
async function readyDeal(owner: BrowserContext) {
  const cpf = newCpf();
  const data = { document: { type: "cpf", value: cpf }, rg: "1234567", ...address };
  const contact = await send<Contact>(owner, "POST", "/contacts", { name: bia, whatsapp: newPhone(), ...data });
  const { id } = await send<{ id: string }>(owner, "POST", "/deals", {
    contact_id: contact.id,
    intent: "buy",
    property_title: "Casa Inventada",
    value_cents: 30_000_000,
  });
  const { version } = await get<Deal>(owner, `/deals/${id}`);
  await send(owner, "PATCH", `/deals/${id}`, { version, fee: { amount_cents: 900_000 } });
  const stages = await get<Schemas["StageDto"][]>(owner, "/stages");
  const stage = (kind: string) => stages.find((stage) => stage.kind === kind)!.id;
  return { id, contactId: contact.id, cpf, stage };
}

const closing = {
  property_title: "Casa Inventada",
  sale_value_cents: 30_000_000,
  fee: { amount_cents: 900_000 },
  closed_on: "2026-01-02",
};

async function expectSettingsClosed(page: Page, context: BrowserContext) {
  await page.goto("/configuracoes/formularios");
  await expect(heading(page, "Formulários do site")).toBeVisible();
  await expect(button(page, "Novo formulário")).toHaveCount(0);
  const form = { name: "Meu", intent: "buy", sites: ["https://site.example"], consent_text: "Autorizo." };
  expect((await call(context, "GET", "/lead-forms")).status).toBe(403);
  expect((await call(context, "POST", "/lead-forms", form)).status).toBe(403);
  expect((await call(context, "POST", "/stages", { name: "Minha etapa" })).status).toBe(403);
}

test("a broker sees every deal with its fee and documents, closes and reopens, and does not manage the account", async ({
  context,
  newContext,
}) => {
  await signUpOwner(context, "Ana");
  const { id, contactId, cpf } = await readyDeal(context);
  const broker = await newContext();
  await joinAccount(context, broker, "Bruno", "broker");
  const page = await broker.newPage();
  const dialog = page.getByRole("dialog");

  await page.goto("/negocios");
  await region(page, "Novo").getByRole("link", { name: bia }).click();
  await expect(region(page, "Imóvel e valores").getByText(/9\.000,00/)).toBeVisible();
  await expect(region(page, "Arquivos")).toBeVisible();

  const revealed = await call<{ data: { value: string } }>(broker, "POST", `/contacts/${contactId}/reveals`, { field: "document" });
  expect(revealed.status).toBe(200);
  expect(JSON.stringify(revealed.body).replace(/[.-]/g, "")).toContain(cpf);

  await button(page, "Fechar negócio").click();
  await dialog.getByRole("button", { name: "Fechar negócio" }).click();
  await expect(page.getByText(/^Negócio fechado em /)).toBeVisible();
  await button(page, "Reabrir").click();
  await dialog.getByLabel("Motivo").fill("Faltou um documento");
  await dialog.getByRole("button", { name: "Reabrir negócio" }).click();
  await expect(page.getByText("Negócio reaberto.")).toBeVisible();
  expect((await get<Deal>(broker, `/deals/${id}`)).closed_on).toBeNull();

  await expectSettingsClosed(page, broker);
});

test("an assistant works every deal without the fee, the documents or the closing", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const { id, contactId, cpf, stage } = await readyDeal(context);
  const assistant = await newContext();
  await joinAccount(context, assistant, "Clara", "assistant");
  const page = await assistant.newPage();
  const read = () => get<Deal>(assistant, `/deals/${id}`);

  await test.step("the API leaves the fee out and refuses what the role does not do", async () => {
    const deal = await read();
    expect(deal).not.toHaveProperty("fee");
    expect(deal.missing).toEqual({ deal: [], contacts: [] });
    const contact = await call<{ data: Contact }>(assistant, "GET", `/contacts/${contactId}`);
    expect(JSON.stringify(contact.body)).not.toContain(cpf);
    const { version } = deal;
    const contactVersion = contact.body.data.version;
    const refused: [string, string, unknown?][] = [
      ["PATCH", `/deals/${id}`, { version, fee: { amount_cents: 1 } }],
      ["POST", `/deals/${id}/close`, { version, ...closing }],
      ["POST", `/deals/${id}/reopen`, { version, stage_id: stage("new"), reason: "Quero reabrir" }],
      ["POST", `/deals/${id}/place`, { version, stage_id: stage("closed"), place: "first" }],
      ["POST", `/contacts/${contactId}/reveals`, { field: "document" }],
      ["PATCH", `/contacts/${contactId}`, { version: contactVersion, rg: "7654321" }],
      ["POST", "/contacts/searches", { document: cpf }],
      ["GET", `/contact-documents?contact_id=${contactId}`],
    ];
    for (const [method, path, body] of refused) {
      expect((await call(assistant, method, path, body)).status, `${method} ${path}`).toBe(403);
    }
    expect(await read()).toEqual(deal);
  });

  await test.step("the screens show no fee, no files and no documents", async () => {
    await page.goto(`/negocios/${id}`);
    await expect(region(page, "Imóvel e valores").getByText(/300\.000,00/)).toBeVisible();
    await expect(page.getByText(/honorários/i)).toHaveCount(0);
    await expect(region(page, "Arquivos")).toHaveCount(0);
    await expect(button(page, "Fechar negócio")).toHaveCount(0);
    await page.goto(`/clientes/${contactId}`);
    await expect(page.getByText("Você não tem acesso aos documentos.")).toBeVisible();
    await expect(region(page, "Arquivos")).toHaveCount(0);
  });

  await test.step("Fechado refuses the card and says why, without the fee", async () => {
    await openBoard(page);
    await button(page, `Mover negócio de ${bia}`).click();
    const sheet = page.getByRole("dialog");
    await expect(sheet.getByRole("radio", { name: "Perdido" })).toBeVisible();
    await expect(sheet.getByRole("radio", { name: "Fechado" })).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(sheet).toHaveCount(0);
    await holdOver(page, bia, "Fechado");
    await expect(region(page, "Fechado").getByText("Não aceita este cartão.")).toBeVisible();
    await page.mouse.up();
    await expect(page.getByText(refusal)).toBeVisible();
    expect((await read()).stage_id).toBe(stage("new"));
  });

  await test.step("the daily work goes on", async () => {
    await page.goto(`/negocios/${id}`);
    await page.getByLabel("Escreva um comentário").fill("Cliente confirmou a visita");
    await button(page, "Comentar").click();
    await expect(region(page, "Comentários e histórico").getByText("Cliente confirmou a visita")).toBeVisible();
    await button(page, "Mover para").click();
    await page.getByRole("dialog").getByRole("radio", { name: "Visita", exact: true }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Mover" }).click();
    await expect(page.getByText(`Negócio de ${bia} movido para Visita.`)).toBeVisible();
    await send(assistant, "POST", "/contacts", { name: "Davi Inventado", whatsapp: newPhone() });
  });

  await test.step("a deal the owner closed is read without the fee and cannot be reopened", async () => {
    const { version } = await get<Deal>(context, `/deals/${id}`);
    await send(context, "POST", `/deals/${id}/close`, { version, ...closing });
    expect(await read()).not.toHaveProperty("fee");
    await page.goto(`/negocios/${id}`);
    await expect(page.getByText(/^Negócio fechado em /)).toBeVisible();
    await expect(button(page, "Reabrir")).toHaveCount(0);
    await expect(page.getByText(/honorários|9\.000,00/i)).toHaveCount(0);
  });

  await expectSettingsClosed(page, assistant);
});
