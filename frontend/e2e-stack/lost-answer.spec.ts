import { randomUUID } from "node:crypto";
import type { BrowserContext, Page } from "@playwright/test";
import { openAll } from "../e2e/record-rows";
import { createBook, dialog, place } from "./finance";
import { openSecurityRow } from "../e2e/security-rows";
import { webUrl } from "./stack";
import {
  button,
  call,
  expect,
  get,
  heading,
  joinAccount,
  newPhone,
  region,
  send,
  shownAccount,
  signUpAgency,
  signUpOwner,
  test,
  type Schemas,
} from "./test";

type Customer = Schemas["ContactDto"];
type CustomerFile = Schemas["ContactDocumentDto"];
const doubt = "Não deu para confirmar se foi salvo. Verifique sua conexão e confira antes de repetir.";

/** The next request like this one runs `meanwhile`, which may send it to the API, and the page gets no answer. */
async function loseNextAnswer(
  page: Page,
  method: "POST" | "PATCH" | "PUT" | "DELETE",
  path: string,
  meanwhile: (sendIt: () => Promise<void>) => Promise<void>,
) {
  let isLost = false;
  await page.route(
    (url) => url.pathname === `/api${path}`,
    async (route) => {
      if (route.request().method() !== method || isLost) return route.continue();
      isLost = true;
      await meanwhile(async () => {
        expect((await route.fetch()).ok()).toBe(true);
      });
      await route.abort();
    },
  );
}

async function sendContract(by: BrowserContext, target: { contact_id: string; deal_id?: string }) {
  const sent = await by.request.post(`${webUrl}/api/contact-documents?${new URLSearchParams({ kind: "contract", ...target })}`, {
    headers: { Origin: webUrl, ...(await shownAccount(by)), "X-File-Name": "contrato.pdf", "Content-Type": "application/octet-stream" },
    data: Buffer.from("%PDF-1.7 contrato"),
  });
  expect(sent.status(), await sent.text()).toBe(201);
}

test("a customer whose save had no answer is said to be saved only when the record is as asked", async ({
  page,
  context,
  newContext,
}) => {
  const { email, password } = await signUpOwner(context, "Ana");
  const phone = await newContext();
  expect((await call(phone, "POST", "/sign-in", { email, password })).status).toBe(200);

  const read = (id: string) => get<Customer>(context, `/contacts/${id}`);
  const renameOnPhone = async (id: string, name: string) => {
    const { version } = await get<Customer>(phone, `/contacts/${id}`);
    await send(phone, "PATCH", `/contacts/${id}`, { name, version });
  };
  const saved = page.getByText("Dados salvos.", { exact: true });

  // A new customer on a new document, so no notice of the step before is on the screen, and its name typed over.
  const rename = async (before: string, after: string) => {
    const { id } = await send<Customer>(context, "POST", "/contacts", { name: before, whatsapp: newPhone() });
    await page.goto(`/clientes/${id}`);
    await expect(heading(page, before)).toBeVisible();
    await page.getByRole("button", { name: "Editar Contato", exact: true }).click();
    const sheet = page.getByRole("dialog", { name: "Editar Contato" });
    await sheet.getByLabel("Nome", { exact: true }).fill(after);
    await expect(saved).toHaveCount(0);
    return { id, sheet, save: () => sheet.getByRole("button", { name: "Salvar", exact: true }).click() };
  };

  await test.step("saved, and the page says so", async () => {
    const { id, sheet, save } = await rename("Bia Inventada", "Bia Inventada de Tal");
    await loseNextAnswer(page, "PATCH", `/contacts/${id}`, (sendIt) => sendIt());
    await save();
    await expect(saved).toBeVisible();
    await expect(sheet).toHaveCount(0);
    await expect(heading(page, "Bia Inventada de Tal")).toBeVisible();
    expect(await read(id)).toMatchObject({ name: "Bia Inventada de Tal" });
  });

  await test.step("not saved: the doubt stays with what was typed, and the next try saves", async () => {
    const { id, sheet, save } = await rename("Caio Inventado", "Caio Inventado de Tal");
    await loseNextAnswer(page, "PATCH", `/contacts/${id}`, async () => {});
    await save();
    await expect(sheet.getByRole("alert")).toContainText(doubt);
    await expect(sheet.getByLabel("Nome", { exact: true })).toHaveValue("Caio Inventado de Tal");
    await expect(saved).toHaveCount(0);
    expect(await read(id)).toMatchObject({ name: "Caio Inventado" });
    await save();
    await expect(saved).toBeVisible();
    await expect(sheet).toHaveCount(0);
    expect(await read(id)).toMatchObject({ name: "Caio Inventado de Tal" });
  });

  await test.step("saved, and changed by the phone before the page reads it: it never says that it saved", async () => {
    const { id, sheet, save } = await rename("Davi Inventado", "Davi do Computador");
    await loseNextAnswer(page, "PATCH", `/contacts/${id}`, async (sendIt) => {
      await sendIt();
      await renameOnPhone(id, "Davi do Celular");
    });
    await save();
    await expect(sheet.getByRole("alert")).toContainText(doubt);
    await save();
    await expect(sheet.getByRole("alert")).toContainText("alterados em outro lugar");
    await expect(sheet.getByLabel("Nome", { exact: true })).toHaveValue("Davi do Computador");
    await expect(saved).toHaveCount(0);
    expect(await read(id)).toMatchObject({ name: "Davi do Celular" });
  });

  await test.step("not saved here, but the phone saved the same: the record is as asked", async () => {
    const { id, sheet, save } = await rename("Eva Inventada", "Eva Inventada de Tal");
    await loseNextAnswer(page, "PATCH", `/contacts/${id}`, () => renameOnPhone(id, "Eva Inventada de Tal"));
    await save();
    await expect(saved).toBeVisible();
    await expect(sheet).toHaveCount(0);
    await expect(heading(page, "Eva Inventada de Tal")).toBeVisible();
  });
});

test("what was removed without an answer is said to be removed only when it is not there any more", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const [me] = await get<Schemas["MemberDto"][]>(context, "/members");
  const { id } = await send<Customer>(context, "POST", "/contacts", { name: "Bia Inventada", whatsapp: newPhone() });
  const followUp = { action: "Ligar", due_on: "2030-01-02", assignee_id: me!.id, contact_id: id };
  await send(context, "POST", "/follow-ups", followUp);
  await sendContract(context, { contact_id: id });
  const files = () => get<CustomerFile[]>(context, `/contact-documents?contact_id=${id}`);
  const followUps = () => get<Schemas["FollowUpDto"][]>(context, `/follow-ups?contact_id=${id}`);
  const confirm = () => page.getByRole("alertdialog").getByRole("button", { name: "Remover", exact: true }).click();
  await page.goto(`/clientes/${id}`);

  await test.step("the file was removed, and the page says so", async () => {
    const [saved] = await files();
    await loseNextAnswer(page, "DELETE", `/contact-documents/${saved!.id}`, (sendIt) => sendIt());
    await button(page, "Remover contrato.pdf").click();
    await confirm();
    await expect(page.getByText("Arquivo removido.", { exact: true })).toBeVisible();
    await expect(button(page, "Remover contrato.pdf")).toHaveCount(0);
    await expect(page.getByText(/^Não deu para confirmar/)).toHaveCount(0);
    expect(await files()).toEqual([]);
  });

  await test.step("the follow-up was not: the doubt stays with it on the list, until another try is answered", async () => {
    const [saved] = await followUps();
    const doubt = page.getByText(
      "Não deu para confirmar se o follow-up “Ligar” foi removido. Verifique sua conexão e confira os follow-ups do cliente antes de repetir.",
      { exact: true },
    );
    const remove = async () => {
      await button(page, "Editar: Ligar").click();
      await page.getByRole("dialog", { name: "Editar follow-up" }).getByRole("button", { name: "Remover follow-up" }).click();
      await confirm();
    };
    await loseNextAnswer(page, "DELETE", `/follow-ups/${saved!.id}`, async () => {});
    await remove();
    await expect(doubt).toBeVisible();
    await expect(button(page, "Editar: Ligar")).toBeVisible();
    await expect(page.getByText("Follow-up removido.", { exact: true })).toHaveCount(0);
    expect(await followUps()).toHaveLength(1);

    await remove();
    await expect(page.getByText("Follow-up removido.", { exact: true })).toBeVisible();
    await expect(doubt).toHaveCount(0);
    await expect(button(page, "Editar: Ligar")).toHaveCount(0);
    expect(await followUps()).toEqual([]);
  });
});

test("sessions that ended without an answer are said to have ended, or lead to the sign-in", async ({ page, context, newContext }) => {
  const { email, password } = await signUpOwner(context, "Ana");
  const phone = await newContext();
  const signInOnPhone = async () => expect((await call(phone, "POST", "/sign-in", { email, password })).status).toBe(200);
  const isSignedIn = async (where: typeof context) => (await call(where, "GET", "/me")).status === 200;
  await signInOnPhone();
  await page.goto("/configuracoes/seguranca");
  await openSecurityRow(page, "Aparelhos conectados");

  await test.step("the one of the other device", async () => {
    const other = (await get<Schemas["SessionDto"][]>(context, "/sessions")).find(({ current }) => !current);
    await loseNextAnswer(page, "DELETE", `/sessions/${other!.id}`, (sendIt) => sendIt());
    await button(page, /^Encerrar sessão: /).click();
    await expect(page.getByText("Sessão encerrada.", { exact: true })).toBeVisible();
    await expect(page.getByText("Nenhum outro aparelho conectado.")).toBeVisible();
    await expect(page.getByText(/^Não deu para confirmar/)).toHaveCount(0);
    expect(await isSignedIn(phone)).toBe(false);
    expect(await isSignedIn(context)).toBe(true);
  });

  await test.step("all of them, with this one: the sign-in, without an error", async () => {
    await signInOnPhone();
    // Asked by the phone: a lost answer leaves this browser with its cookies, and sending it from here would clear them.
    await loseNextAnswer(page, "DELETE", "/sessions", () => send(phone, "DELETE", "/sessions"));
    await button(page, "Encerrar todas as sessões").click();
    await button(page, "Encerrar todas").click();
    await expect(page).toHaveURL("/entrar?aviso=sessao-encerrada&voltar=%2Fconfiguracoes%2Fseguranca");
    await expect(page.getByText("Sua sessão terminou. Entre de novo.", { exact: true })).toBeVisible();
    await expect(page.getByText(/^Não (deu|foi)/)).toHaveCount(0);
    expect(await isSignedIn(context)).toBe(false);
    expect(await isSignedIn(phone)).toBe(false);
  });
});

test("what somebody stops seeing while its removal is lost is never said to be removed", async ({ context, newContext }) => {
  test.setTimeout(180_000);
  const [bruno, caio] = [await newContext(), await newContext()];
  await signUpAgency(context, "Ana");
  const names = [await joinAccount(context, bruno, "Bruno", "broker"), await joinAccount(context, caio, "Caio", "broker")];
  const members = await get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
  const [brunoId, caioId] = names.map(({ name }) => members.find((member) => member.name === name)!.id);
  const page = await caio.newPage();

  await test.step("the file of a deal that is not of this broker any more, whose customer still is", async () => {
    const { id: contact_id } = await send<Customer>(caio, "POST", "/contacts", { name: "Bia Inventada", whatsapp: newPhone(), ownership: "me" });
    const { id: deal_id } = await send<{ id: string }>(caio, "POST", "/deals", { contact_id, intent: "buy" });
    const share = async (assignee_ids: string[]) => {
      const { version } = await get<Schemas["DealDto"]>(context, `/deals/${deal_id}`);
      await send(context, "PATCH", `/deals/${deal_id}`, { version, assignee_ids });
    };
    await share([brunoId!, caioId!]);
    await sendContract(caio, { contact_id, deal_id });
    const files = (by: BrowserContext) => get<CustomerFile[]>(by, `/contact-documents?deal_id=${deal_id}`);
    const [saved] = await files(caio);

    await page.goto(`/clientes/${contact_id}`);
    await loseNextAnswer(page, "DELETE", `/contact-documents/${saved!.id}`, () => share([brunoId!]));
    await button(page, "Remover contrato.pdf").click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Remover", exact: true }).click();
    await expect(
      page.getByText(
        "Não deu para confirmar se o arquivo “contrato.pdf” foi removido. Verifique sua conexão e confira a lista de arquivos antes de repetir.",
        { exact: true },
      ),
    ).toBeVisible();
    await expect(page.getByText("Arquivo removido.", { exact: true })).toHaveCount(0);

    // Only the deal was lost, and the file is still there for who has it.
    expect((await call(caio, "GET", `/contacts/${contact_id}`)).status).toBe(200);
    expect((await call(caio, "GET", `/deals/${deal_id}`)).status).toBe(404);
    expect(await files(caio)).toEqual([]);
    expect((await files(bruno)).map(({ id }) => id)).toEqual([saved!.id]);
  });

  await test.step("the owner of a property who passed to another broker", async () => {
    const name = "Berta Inventada";
    const owner = await send<Customer>(context, "POST", "/contacts", { name, whatsapp: newPhone(), ownership: "agency" });
    const passTo = async (assignee_id: string) => {
      const { version } = await get<Customer>(context, `/contacts/${owner.id}`);
      await send(context, "PUT", `/contacts/${owner.id}/assignee`, { version, assignee_id });
    };
    await passTo(caioId!);
    const property = await send<Schemas["PropertyDto"]>(caio, "POST", "/properties", {
      action_id: randomUUID(),
      belongs_to: "agency",
      title: "Casa Inventada",
      purpose: "sale",
      category: "house",
      state: "GO",
      city: "Goiânia",
      district: "Setor Inventado",
    } satisfies Schemas["RegisterPropertyBody"]);
    const at = `/properties/${property.id}/owners`;
    await send(caio, "PUT", at, { version: property.version, contact_ids: [owner.id] });
    const owners = async (by: BrowserContext) => (await get<Schemas["PropertyOwnersDto"]>(by, at)).owners.map(({ contact_id }) => contact_id ?? null);

    await page.goto(`/imoveis/${property.id}`);
    await expect(heading(page, "Casa Inventada")).toBeVisible();
    await openAll(page);
    const section = region(page, "Proprietários");
    const takeOut = section.getByRole("button", { name: /^Tirar deste imóvel\s*: Berta Inventada$/ });
    await loseNextAnswer(page, "PUT", at, () => passTo(brunoId!));
    await takeOut.click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Tirar", exact: true }).click();
    await expect(
      page.getByText(
        `Não deu para confirmar se o proprietário ${name} foi removido do imóvel. Verifique sua conexão e confira os proprietários do imóvel antes de repetir.`,
        { exact: true },
      ),
    ).toBeVisible();
    await expect(page.getByText("Proprietário removido do imóvel.", { exact: true })).toHaveCount(0);

    // The property still has the owner: this broker has the row without the customer, and who manages has all of it.
    await expect(takeOut).toHaveCount(0);
    expect((await call(caio, "GET", `/contacts/${owner.id}`)).status).toBe(404);
    expect(await owners(caio)).toEqual([null]);
    expect(await owners(context)).toEqual([owner.id]);
  });
});

test("the payment of a charge sent again after a lost answer creates one expense", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const book = await createBook(context, "Pessoal", "personal");
  const at = `/finance/books/${book.id}/charges`;
  const { responsibles } = await call<Schemas["ChargeListResponse"]>(context, "GET", at).then(({ body }) => body);
  const charge = await send<Schemas["ChargeDto"]>(context, "POST", at, {
    action_id: randomUUID(),
    name: "Internet Inventada",
    payment_method: "pix",
    amount: 15_000,
    frequency: "monthly",
    due_day: 10,
    notice_day: 5,
    category: book.category("Essencial"),
    responsible: responsibles[0]!.id,
    notify: true,
    paid_until: "2026-09-10",
  });
  await page.goto(place("/avisos", book));
  await button(page, "Registrar pagamento de Internet Inventada").click();
  const sheet = dialog(page, "Registrar pagamento de Internet Inventada");
  const pay = sheet.getByRole("button", { name: "Registrar pagamento", exact: true });
  await loseNextAnswer(page, "POST", `${at}/${charge.id}/payments`, (sendIt) => sendIt());
  await pay.click();
  await expect(sheet.getByRole("alert")).toContainText("Não deu para confirmar se foi salvo.");
  await expect(sheet).toContainText("Vencimento de 10/10/2026");
  await pay.click();
  await expect(page.getByText(/^Pagamento registrado\./)).toBeVisible();
  await expect(sheet).toHaveCount(0);
  const { body } = await call<Schemas["ChargeWithPaymentsResponse"]>(context, "GET", `${at}/${charge.id}`);
  expect(body.data.paid_until).toBe("2026-10-10");
  expect(body.payments).toHaveLength(1);
  const entries = await get<Schemas["EntryDto"][]>(context, `/finance/books/${book.id}/entries`);
  expect(entries).toHaveLength(1);
});
