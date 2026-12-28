import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";
import type { BrowserContext, Page } from "@playwright/test";
import { openAll } from "../e2e/record-rows";
import { databaseDump, newCpf, routinesUntil } from "./stack";
import { address, button, call, expect, get, heading, joinAccount, newPhone, region, send, signUpAgency, signUpOwner, test, type Schemas } from "./test";

type Contact = Schemas["ContactDto"];
type Referral = Schemas["ReferralDto"];
type Deal = Schemas["DealDto"];

test.describe.configure({ timeout: 240_000 });
// A skipped case proves nothing, so a stack without them fails here.
test.beforeAll(() => {
  const off = ["DEPARTURES_ENABLED", "DEPARTURE_PACKAGES_ENABLED"].filter((name) => process.env[name] !== "true");
  if (off.length > 0) throw new Error(`${off.join(" and ")} must be true here and in the stack, as \`make e2e-stack\` does`);
});

const today = new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date());
const register = (context: BrowserContext, name: string, ownership?: "me" | "agency") =>
  send<Contact>(context, "POST", "/contacts", { name, whatsapp: newPhone(), ownership });
const referralOf = (context: BrowserContext, id: string) => get<Referral | null>(context, `/contacts/${id}/referral`);
const refer = (context: BrowserContext, id: string, referrer_id: string) =>
  send(context, "PUT", `/contacts/${id}/referral`, { referrer_id, note: "Anotação inventada" });
const openDeal = async (context: BrowserContext, contact_id: string) =>
  (await send<{ id: string }>(context, "POST", "/deals", { contact_id, intent: "buy", property_title: "Casa Inventada" })).id;

const saved = (page: Page, text: string) => expect(page.getByText(text, { exact: true })).toBeVisible();

test("who referred a customer is recorded, changed, marked and removed on the screen, and stays after a reload", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const rosa = await register(context, "Rosa Indicadora");
  const davi = await register(context, "Davi Indicado");
  await page.goto(`/clientes/${davi.id}`);
  const block = region(page, "Indicado por");
  const sheet = page.getByRole("dialog", { name: "Indicado por" });

  await test.step("one already registered", async () => {
    await block.getByRole("button", { name: "Registrar quem indicou" }).click();
    await sheet.getByRole("searchbox").fill("Davi");
    await expect(sheet.getByText(/É este cliente/)).toBeVisible();
    await sheet.getByRole("searchbox").fill("Rosa");
    await sheet.getByRole("button", { name: /^Rosa Indicadora/ }).click();
    await sheet.getByLabel("Observação (opcional)").fill("Vizinha dele.");
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(sheet).toBeHidden();
    await saved(page, "Indicação salva.");
    await page.reload();
    await expect(block.getByRole("link", { name: "Rosa Indicadora" })).toHaveAttribute("href", `/clientes/${rosa.id}`);
    await expect(block.getByText("Vizinha dele.")).toBeVisible();
    await expect(block.getByText("Recebida")).toBeVisible();
  });
  const first = (await referralOf(context, davi.id))!.details!;

  await test.step("the state comes from the deals", async () => {
    const id = await openDeal(context, davi.id);
    await page.reload();
    await expect(block.getByText("Em andamento")).toBeVisible();
    const { version } = await get<Deal>(context, `/deals/${id}`);
    const agreed = { property_title: "Casa Inventada", sale_value_cents: 30_000_000, fee: { amount_cents: 900_000 } };
    const document = { type: "cpf", value: newCpf() };
    await send(context, "PATCH", `/contacts/${davi.id}`, { version: davi.version, document, rg: "1234567", ...address });
    await send(context, "POST", `/deals/${id}/close`, { version, closed_on: today, ...agreed });
    await page.reload();
    await expect(block.getByText("Deu certo")).toBeVisible();
    await page.goto(`/clientes/${rosa.id}`);
    const made = region(page, "Indicações feitas");
    await expect(made.getByText("1 indicação · 1 deu certo").last()).toBeVisible();
    await made.getByRole("link", { name: "Davi Indicado" }).click();
    await expect(heading(page, "Davi Indicado")).toBeVisible();
  });

  await test.step("not valid, and changed to somebody registered there: the first date stays and the mark goes", async () => {
    await block.getByRole("button", { name: "Marcar como não válida" }).click();
    const mark = page.getByRole("dialog", { name: "Marcar como não válida" });
    await mark.getByLabel("Motivo").fill("Já era cliente.");
    await mark.getByRole("button", { name: "Marcar como não válida" }).click();
    await expect(mark).toBeHidden();
    await expect(block.getByText("Já era cliente.")).toBeVisible();

    await block.getByRole("button", { name: "Editar indicação" }).click();
    await sheet.getByRole("button", { name: "Trocar quem indicou" }).first().click();
    await sheet.getByRole("searchbox").fill("Bento Indicador");
    await sheet.getByRole("button", { name: "Cadastrar novo cliente" }).click();
    await sheet.getByRole("textbox", { name: "WhatsApp" }).fill(newPhone());
    const change = sheet.getByRole("button", { name: "Trocar quem indicou" });
    await change.click();
    await expect(sheet.getByText("Conte o motivo da troca.")).toBeVisible();
    await sheet.getByLabel("Motivo da troca").fill("Disse o nome errado.");
    await change.click();
    await expect(sheet).toBeHidden();
    await page.reload();
    await expect(block.getByRole("link", { name: "Bento Indicador" })).toBeVisible();
    await expect(block.getByText("Já era cliente.")).toHaveCount(0);
    const now = (await referralOf(context, davi.id))!.details!;
    expect(now).toMatchObject({ recorded_at: first.recorded_at, invalid_reason: null, state: "succeeded" });
  });

  await test.step("the filter brings only who referred somebody", async () => {
    await page.goto("/clientes?indicou=1");
    await expect(page.getByRole("link", { name: "Bento Indicador", exact: true }).filter({ visible: true })).toBeVisible();
    for (const name of ["Rosa Indicadora", "Davi Indicado"]) {
      await expect(page.getByRole("link", { name, exact: true })).toHaveCount(0);
    }
  });

  await test.step("removed, and the history says it without a name", async () => {
    await page.goto(`/clientes/${davi.id}`);
    await block.getByRole("button", { name: "Remover indicação" }).click();
    const remove = page.getByRole("dialog", { name: "Remover indicação" });
    await remove.getByLabel("Motivo").fill("Engano.");
    await remove.getByRole("button", { name: "Remover indicação" }).click();
    await expect(remove).toBeHidden();
    await expect(block.getByRole("button", { name: "Registrar quem indicou" })).toBeVisible();
    await page.reload();
    await region(page, "Linha do tempo").getByRole("button", { name: "Ver tudo" }).click();
    await expect(page.getByText("Quem indicou este cliente mudou").first()).toBeVisible();
    await expect(page.getByText("Indicação removida").first()).toBeVisible();
    const history = await page.getByRole("main").innerText();
    for (const typed of ["Rosa", "Bento", "Engano", "nome errado"]) expect(history).not.toContain(typed);
    expect(await referralOf(context, davi.id)).toBeNull();
  });
});

test("the referral of an account stays there, and its file has no name", async ({ page, context, newContext }) => {
  await signUpOwner(context, "Ana");
  const mark = newPhone();
  const name = `Rosa Segredo ${mark}`;
  const rosa = await register(context, name);
  const davi = await register(context, "Davi Indicado");
  await refer(context, davi.id, rosa.id);
  const other = await newContext();
  await signUpOwner(other, "Bia");
  const own = await register(other, "Cliente da Bia");
  for (const path of [`/contacts/${davi.id}/referral`, `/contacts/${rosa.id}/referrals-made`]) {
    expect((await call(other, "GET", path)).status, path).toBe(404);
  }
  expect((await call(other, "PUT", `/contacts/${own.id}/referral`, { referrer_id: rosa.id })).status).toBe(422);

  const exported = JSON.stringify((await call(context, "POST", `/contacts/${davi.id}/exports`)).body);
  expect(exported).toContain("Anotação inventada");
  expect(exported).not.toContain(mark);

  await test.step("the screen shows what was typed, also of a removed customer whose referral was erased", async () => {
    const download = async (warning: string, texts: string[]) => {
      const sheet = page.getByRole("dialog", { name: "Exportar dados de Davi Indicado" });
      await sheet.getByRole("button", { name: "Baixar arquivo" }).click();
      const notice = sheet.getByRole("note").filter({ hasText: `O arquivo não diz quem indicou, mas leva ${warning}` });
      await expect(notice).toBeVisible();
      await expect(notice.getByRole("definition")).toHaveText(texts);
      const waiting = page.waitForEvent("download");
      await sheet.getByRole("button", { name: "Baixar mesmo assim" }).click();
      const file = await readFile(await (await waiting).path(), "utf8");
      for (const text of texts) expect(file).toContain(text);
      expect(file).not.toContain(mark);
    };
    const caio = await register(context, "Caio Indicador");
    const version = async () => (await referralOf(context, davi.id))!.details!.version;
    const changed = { referrer_id: caio.id, note: "Vizinho dele.", version: await version(), reason: "Era outra pessoa." };
    await send(context, "PUT", `/contacts/${davi.id}/referral`, changed);
    await page.goto(`/clientes/${davi.id}`);
    await button(page, "Exportar dados").click();
    await download("a observação e o motivo da troca como foram escritos. Leia os dois antes de entregar", ["Vizinho dele.", "Era outra pessoa."]);

    await send(context, "POST", `/contacts/${davi.id}/referral/remove`, { version: await version(), reason: "Engano meu." });
    await send(context, "DELETE", `/contacts/${davi.id}`);
    await page.goto("/clientes/removidos");
    await button(page, /^Exportar dados de Davi Indicado/).click();
    await download("o motivo da troca e o motivo da remoção como foram escritos.", ["Era outra pessoa.", "Engano meu."]);
  });
});

test("an anonymized referrer leaves no name", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const mark = newPhone();
  const name = `Rosa Segredo ${mark}`;
  const rosa = await register(context, name);
  const davi = await register(context, "Davi Indicado");
  await refer(context, davi.id, rosa.id);
  await send(context, "POST", `/contacts/${rosa.id}/anonymize`, { name });
  await page.goto(`/clientes/${davi.id}`);
  await expect(region(page, "Indicado por").getByText("Pessoa removida")).toBeVisible();
  await expect.poll(() => databaseDump().includes(mark)).toBe(false);
});

test("a broker reads no name they may not see, and a departure takes only the referral they recorded", async ({ context, newContext }) => {
  await signUpAgency(context, "Ana");
  const bruno = await newContext();
  const { name, password } = await joinAccount(context, bruno, "Bruno", "broker");
  const mark = newPhone();
  const hidden = await register(context, `Rosa da Casa ${mark}`, "agency");
  const bia = await register(bruno, "Bia Inventada", "me");
  await refer(context, bia.id, hidden.id);
  // One that Bruno recorded, between two customers of theirs: it goes.
  const [caio, lia] = [await register(bruno, "Caio Inventado", "me"), await register(bruno, "Lia Inventada", "me")];
  await refer(bruno, lia.id, caio.id);

  const page = await bruno.newPage();
  await page.goto(`/clientes/${bia.id}`);
  const block = region(page, "Indicado por");
  await expect(block.getByText("Indicação registrada").last()).toBeVisible();
  await expect(block.getByRole("button", { name: /indicou|indicação|válida/ })).toHaveCount(0);
  expect(JSON.stringify(await referralOf(bruno, bia.id))).not.toContain(mark);

  await test.step("the pages say it before", async () => {
    await page.goto("/configuracoes/membros/sair");
    await expect(page.getByText("Quem indicou um cliente só vai com você, com a observação e o motivo de não valer, se só você registrou e se quem indicou também for.")).toBeVisible();
    await region(page, "Clientes que vão com você").getByRole("button", { expanded: false }).click();
    await button(page, "Ver o que vai e o que fica de Bia Inventada").click();
    await expect(page.getByRole("dialog", { name: "O que vai e o que fica" }).getByText("Quem indicou o cliente, com a observação e o motivo de não valer, a não ser que só você tenha registrado e que essa pessoa também vá.")).toBeVisible();
    const members = await get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
    const ana = await context.newPage();
    await ana.goto(`/configuracoes/membros/${members.find((member) => member.name === name)!.id}/remover`);
    await expect(ana.getByText("Quem indicou um cliente só vai para o corretor, com a observação e o motivo de não valer, se só ele registrou e se quem indicou também for.")).toBeVisible();
  });

  await test.step("and only the one Bruno recorded arrives", async () => {
    const { version } = await get<Schemas["DeparturePreviewDto"]>(bruno, "/departure-preview");
    await send(bruno, "POST", "/member-departures/start", { version, current_password: password });
    await send(bruno, "POST", "/workspaces", { name: "Conta do Bruno", document_type: "cpf", document: newCpf() });
    const arrived = () => get<Contact[]>(bruno, "/contacts?per_page=100");
    await routinesUntil(async () => (await arrived()).length === 3);
    const own = await arrived();
    expect(own.map((contact) => contact.name).sort()).toEqual(["Bia Inventada", "Caio Inventado", "Lia Inventada"]);
    const idOf = (name: string) => own.find((contact) => contact.name === name)!.id;
    for (const name of ["Bia Inventada", "Caio Inventado"]) expect(await referralOf(bruno, idOf(name))).toBeNull();
    await page.goto(`/clientes/${idOf("Bia Inventada")}`);
    await expect(block.getByRole("button", { name: "Registrar quem indicou" })).toBeVisible();
    await page.goto(`/clientes/${idOf("Lia Inventada")}`);
    await expect(block.getByRole("link", { name: "Caio Inventado" })).toHaveAttribute("href", `/clientes/${idOf("Caio Inventado")}`);
    await expect(block.getByText("Anotação inventada")).toBeVisible();
  });
});

test("who referred a property is recorded on the screen, follows its status and leaves no name", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const mark = newPhone();
  const name = `Rosa Segredo ${mark}`;
  const rosa = await register(context, name);
  const { id, version } = await send<Schemas["PropertyDto"]>(context, "POST", "/properties", {
    action_id: randomUUID(), purpose: "sale", category: "house", state: "GO", city: "Goiânia", district: "Centro",
  });
  await page.goto(`/imoveis/${id}`);
  await openAll(page);
  const block = region(page, "Indicado por");
  await block.getByRole("button", { name: "Registrar quem indicou" }).click();
  const sheet = page.getByRole("dialog", { name: "Indicado por" });
  await sheet.getByRole("searchbox").fill("Rosa");
  await sheet.getByRole("button", { name: /^Rosa Segredo/ }).click();
  await sheet.getByRole("button", { name: "Salvar" }).click();
  await expect(sheet).toBeHidden();
  await expect(block.getByText("Em andamento")).toBeVisible();
  await send(context, "PUT", `/properties/${id}/status`, { version, status: "sold" });
  await page.reload();
  await openAll(page);
  await expect(block.getByText("Deu certo")).toBeVisible();
  await page.goto(`/clientes/${rosa.id}`);
  await expect(region(page, "Imóveis indicados").getByText("1 indicação · 1 deu certo").last()).toBeVisible();

  await send(context, "POST", `/contacts/${rosa.id}/anonymize`, { name });
  await page.goto(`/imoveis/${id}`);
  await openAll(page);
  await expect(block.getByText("Pessoa removida")).toBeVisible();
  await expect.poll(() => databaseDump().includes(mark)).toBe(false);
});
