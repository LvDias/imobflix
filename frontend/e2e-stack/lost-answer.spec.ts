import type { Page } from "@playwright/test";
import { webUrl } from "./stack";
import { button, call, expect, get, heading, newPhone, send, shownAccount, signUpOwner, test, type Schemas } from "./test";

type Customer = Schemas["ContactDto"];
const doubt = "Não deu para confirmar se foi salvo. Verifique sua conexão e confira antes de repetir.";

/** The next request like this one runs `meanwhile`, which may send it to the API, and the page gets no answer. */
async function loseNextAnswer(
  page: Page,
  method: "PATCH" | "DELETE",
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
  const file = await context.request.post(`${webUrl}/api/contact-documents?kind=contract&contact_id=${id}`, {
    headers: { Origin: webUrl, ...(await shownAccount(context)), "X-File-Name": "contrato.pdf", "Content-Type": "application/octet-stream" },
    data: Buffer.from("%PDF-1.7 contrato"),
  });
  expect(file.status()).toBe(201);
  const files = () => get<Schemas["ContactDocumentDto"][]>(context, `/contact-documents?contact_id=${id}`);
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
