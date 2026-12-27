import { randomUUID } from "node:crypto";
import type { BrowserContext, Page } from "@playwright/test";
import { address, choose, expectOpens, picture, statuses } from "./files";
import { databaseDump, webUrl } from "./stack";
import { onePage, scan } from "../e2e/one-page";
import { openAll } from "../e2e/record-rows";
import { auditRecords, call, expect, get, heading, newPhone, region, send, shownAccount, signUpOwner, test, type Schemas } from "./test";

type Property = Schemas["PropertyDto"];
type Authorization = Schemas["PropertyAuthorizationDto"];

test.describe.configure({ timeout: 180_000 });

/** A property with one owner, whose texts have the mark. */
async function registerOwned(context: BrowserContext, mark: string) {
  const owner = await send<Schemas["ContactDto"]>(context, "POST", "/contacts", { name: `Olga ${mark}`, whatsapp: newPhone() });
  const { id, version } = await send<Property>(context, "POST", "/properties", {
    action_id: randomUUID(), purpose: "sale", category: "apartment", state: "GO", city: "Goiânia", district: `Setor ${mark}`,
  });
  await send(context, "PUT", `/properties/${id}/owners`, { version, contact_ids: [owner.id] });
  return { owner, property: await get<Property>(context, `/properties/${id}`) };
}

const authorizations = (context: BrowserContext, id: string) => get<Authorization[]>(context, `/properties/${id}/authorizations`);

/** Slow enough for the screen to show how much was sent, while the work lasts. */
async function onSlowUpload(page: Page, work: () => Promise<void>) {
  const session = await page.context().newCDPSession(page);
  const limit = (uploadThroughput: number) =>
    session.send("Network.emulateNetworkConditions", { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput });
  await limit(1024 * 1024);
  await work();
  await limit(-1);
  await session.detach();
}
const partSent = /^Enviando… [1-9]\d?%$/;

test("a file and a signed authorization are sent with their progress, and open in a new tab", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const { owner, property } = await registerOwned(context, "Inventada");
  await page.goto(`/imoveis/${property.id}`);
  await openAll(page);

  await test.step("a file of the property", async () => {
    const files = region(page, "Arquivos");
    const plan = picture("planta-inventada.png");
    await files.getByLabel("Tipo do documento").selectOption("Planta");
    await onSlowUpload(page, async () => {
      await choose(page, files.getByRole("button", { name: "Escolher arquivo" }), plan);
      await expect(files.getByText(partSent)).toBeVisible();
      await expect(files.getByRole("progressbar", { name: "Envio do arquivo" })).toBeVisible();
      await expect(files.getByText("Arquivo enviado.")).toBeVisible();
    });
    await expect(files.getByRole("listitem")).toHaveCount(1);
    await expectOpens(page, files.getByRole("button", { name: `Abrir ${plan.name} (nova aba)` }), plan);
  });

  // Behind the same Caddy as in the site, whose policy the worker follows.
  await test.step("the preview of a PDF", async () => {
    const files = region(page, "Arquivos");
    await files.getByLabel("Tipo do documento").selectOption("Planta");
    const blue = { name: "planta-azul.pdf", mimeType: "application/pdf", buffer: onePage("0 0 1 rg 0 0 200 300 re f") };
    await choose(page, files.getByRole("button", { name: "Escolher arquivo" }), blue);
    // The one of the frame where it was chosen, and not of the list.
    await expect(files.locator("canvas").and(page.locator(":not(li *)"))).toBeVisible();
    await expect(files.getByRole("listitem")).toHaveCount(2);
    await files.getByLabel("Tipo do documento").selectOption("Planta");
    await choose(page, files.getByRole("button", { name: "Escolher arquivo" }), {
      ...blue, name: "planta-digitalizada.pdf", buffer: onePage(scan),
    });
    await expect(files.getByRole("listitem")).toHaveCount(3);
  });

  await test.step("the previews of the saved files, only with the block open, once each and in the audit", async () => {
    // Each file was asked for when its line was first seen.
    for (const item of await region(page, "Arquivos").getByRole("listitem").all()) await item.scrollIntoViewIfNeeded();
    const previews = async () => (await auditRecords(context)).filter(({ action }) => action === "previewed").length;
    await expect.poll(previews, { timeout: 30_000 }).toBe(3);
    const asked: string[] = [];
    page.on("request", (request) => {
      if (request.url().endsWith("/previews")) asked.push(request.url());
    });
    await page.reload();
    await expect(page.getByRole("button", { name: "Abrir tudo", exact: true })).toBeVisible();
    await page.waitForLoadState("networkidle");
    expect(asked).toEqual([]);

    await openAll(page);
    const files = region(page, "Arquivos");
    const line = (name: string) => files.getByRole("listitem").filter({ hasText: name });
    for (const name of ["planta-inventada.png", "planta-azul.pdf", "planta-digitalizada.pdf"]) {
      await line(name).scrollIntoViewIfNeeded();
      if (name !== "planta-digitalizada.pdf") await expect(line(name).locator("canvas")).toBeVisible();
    }
    await expect.poll(() => asked.length).toBe(3);
    await expect.poll(() => page.workers().length).toBe(0);
    await expect(line("planta-digitalizada.pdf").locator("canvas")).toBeHidden();

    await page.getByRole("button", { name: "Fechar tudo", exact: true }).click();
    await expect(line("planta-azul.pdf")).toBeHidden();
    await openAll(page);
    await line("planta-azul.pdf").scrollIntoViewIfNeeded();
    await expect(line("planta-azul.pdf").locator("canvas")).toBeVisible();
    await page.waitForLoadState("networkidle");
    expect(new Set(asked).size).toBe(3);
    expect(asked).toHaveLength(3);
    await expect.poll(previews, { timeout: 30_000 }).toBe(6);
  });

  const section = region(page, "Autorização para anunciar");
  const signed = picture("autorizacao-inventada.png");
  await test.step("the authorization, registered with its file", async () => {
    await expect(section.getByText("Sem autorização para anunciar")).toBeVisible();
    await section.getByRole("button", { name: "Registrar autorização" }).click();
    const form = page.getByRole("dialog", { name: "Registrar autorização" });
    await expect(form.getByRole("checkbox", { name: owner.name })).toBeChecked();
    await form.getByLabel("A quem foi dada").fill("Imobiliária Inventada");
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByLabel("Início").fill("2026-01-02");
    await form.getByRole("radio", { name: "Prazo indeterminado" }).click();
    await form.getByRole("radio", { name: "Não", exact: true }).click();
    await form.getByRole("button", { name: "Continuar" }).click();
    await choose(page, form.getByRole("button", { name: /^Arquivo assinado \(opcional\)/ }), signed);
    await expect(form.getByText(`${signed.name} (3 MB)`)).toBeVisible();
    await onSlowUpload(page, async () => {
      await form.getByRole("button", { name: "Salvar" }).click();
      await expect(form.getByRole("button", { name: partSent })).toBeVisible();
      await expect(page.getByText("Autorização registrada.").first()).toBeVisible();
    });
    await expect(form).toBeHidden();
    await expect(section.getByText("Em vigor")).toBeVisible();
    await expect(section.getByText(signed.name)).toBeVisible();
    await expectOpens(page, section.getByRole("button", { name: /^Abrir arquivo/ }), signed);
  });

  await test.step("another file takes the place of the first, which leaves the storage", async () => {
    const [{ id }] = await authorizations(context, property.id);
    const old = await address(context, `/properties/${property.id}/authorizations/${id}/file`);
    expect(await statuses(page.request, [old])).toEqual([200]);
    const corrected = picture("autorizacao-corrigida.png");
    await section.getByRole("button", { name: /^Mais ações/ }).click();
    await section.getByRole("button", { name: /^Trocar arquivo/ }).click();
    const form = page.getByRole("dialog", { name: "Arquivo assinado" });
    await choose(page, form.getByRole("button", { name: /^Novo arquivo/ }), corrected);
    await form.getByRole("checkbox", { name: /^Apagar o arquivo atual/ }).click();
    await onSlowUpload(page, async () => {
      await form.getByRole("button", { name: "Trocar arquivo assinado" }).click();
      await expect(form.getByRole("button", { name: partSent })).toBeVisible();
      await expect(page.getByText("Arquivo assinado trocado.").first()).toBeVisible();
    });
    await expect(form).toBeHidden();
    await expect(section.getByText(corrected.name)).toBeVisible();
    await expect.poll(() => statuses(page.request, [old])).toEqual([404]);
    await expectOpens(page, section.getByRole("button", { name: /^Abrir arquivo/ }), corrected);
    await section.getByRole("button", { name: /^Histórico/ }).click();
    await expect(section.getByText("Arquivo assinado trocado")).toBeVisible();
  });
});

test("anonymizing the only owner erases the property, the authorization and the files from the storage", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const mark = `Marca${newPhone()}`;
  const { owner, property } = await registerOwned(context, mark);
  const path = `/properties/${property.id}`;
  const pdf = (name: string) => ({ name, mimeType: "application/pdf", buffer: Buffer.from(`%PDF-1.7 ${name}`) });
  const headers = { Origin: webUrl, ...(await shownAccount(context)) };
  const terms = {
    purpose: "sale", signer_ids: [owner.id], given_to: `Imobiliária ${mark}`, is_exclusive: false, starts_on: "2026-01-02", has_no_end: true,
  } satisfies Schemas["PropertyAuthorizationTerms"];
  const registered = await context.request.post(`${webUrl}/api${path}/authorizations?action_id=${randomUUID()}`, {
    headers,
    multipart: { terms: JSON.stringify(terms), file: pdf(`autorizacao-${mark}.pdf`) },
  });
  expect(registered.status(), await registered.text()).toBe(201);
  const authorization = ((await registered.json()) as { data: Authorization }).data;
  expect(authorization.file?.file_name).toBe(`autorizacao-${mark}.pdf`);
  const sent = await context.request.post(`${webUrl}/api${path}/documents?kind=registry_record`, {
    headers: { ...headers, "X-File-Name": `matricula-${mark}.pdf`, "Content-Type": "application/octet-stream" },
    data: pdf(`matricula-${mark}.pdf`).buffer,
  });
  expect(sent.status(), await sent.text()).toBe(201);
  const document = ((await sent.json()) as { data: { id: string } }).data;
  const reveals = [`${path}/authorizations/${authorization.id}/file`, `${path}/documents/${document.id}`];
  const files = await Promise.all(reveals.map((one) => address(context, one)));
  expect(await statuses(page.request, files)).toEqual([200, 200]);
  expect(databaseDump()).toContain(mark);
  // An event not read yet still has what it says.
  await expect.poll(async () => (await auditRecords(context)).map(({ entity_id }) => entity_id), { timeout: 30_000 }).toContain(document.id);

  const record = await context.newPage();
  await record.goto(`/imoveis/${property.id}`);
  await openAll(record);
  await expect(region(record, "Autorização para anunciar").getByText(`autorizacao-${mark}.pdf`)).toBeVisible();

  await page.goto(`/clientes/${owner.id}`);
  await region(page, "Dados e privacidade").getByRole("button", { name: "Anonimizar", exact: true }).click();
  const sheet = page.getByRole("dialog");
  await test.step("the sheet shows the property and the authorization before erasing", async () => {
    await expect(sheet.getByRole("list", { name: /^Nestes imóveis não há outro proprietário/ }).getByRole("listitem")).toHaveText([
      `${property.code}, ${property.title}`,
    ]);
    const erased = sheet.getByRole("list", { name: /^A autorização que só esta pessoa deu é apagada/ }).getByRole("listitem");
    await expect(erased).toHaveCount(1);
    await expect(erased).toContainText(property.code);
    await expect(erased).toContainText("1 autorização, com o arquivo assinado");
    await expect(sheet.getByRole("heading", { name: /que ficam$/ })).toHaveCount(0);
  });
  await sheet.getByRole("textbox").fill(owner.name);
  await sheet.getByRole("button", { name: "Anonimizar" }).click();
  await expect(page.getByText("Dados apagados.")).toBeVisible();

  await test.step("the files leave the storage, and no address opens them", async () => {
    await expect.poll(() => statuses(page.request, files)).toEqual([404, 404]);
    for (const one of reveals) expect((await call(context, "POST", `${one}/reveals`)).status, one).toBe(404);
  });

  await test.step("only what the rule keeps stays of the property", async () => {
    const kept = await get<Property>(context, path);
    expect(kept).toMatchObject({ code: property.code, purpose: "sale", category: "apartment", city: "Goiânia", status: "off_market" });
    expect(kept.anonymized_at).toBeTruthy();
    expect(await authorizations(context, property.id)).toEqual([]);
    expect(await get(context, `${path}/documents`)).toEqual([]);
    expect(JSON.stringify(kept)).not.toContain(mark);
    expect(databaseDump().split("\n").filter((line) => line.includes(mark))).toEqual([]);
  });

  await test.step("no page shows them, not even the one left open", async () => {
    await expect(record.getByText(/^Os dados deste imóvel foram apagados a pedido do proprietário/)).toBeVisible();
    await expect(record.getByRole("region", { name: /^(Autorização para anunciar|Arquivos)$/ })).toHaveCount(0);
    for (const tab of [page, record]) expect(await tab.content()).not.toContain(mark);
    await page.goto(`/imoveis/${property.id}`);
    await expect(heading(page, "Apartamento, Goiânia")).toBeVisible();
    expect(await page.content()).not.toContain(mark);
  });
});
