import type { Page } from "@playwright/test";
import { call, expect, get, heading, newPhone, send, signUpOwner, test, type Schemas } from "./test";

type Customer = Schemas["ContactDto"];
const doubt = "Não deu para confirmar se foi salvo. Verifique sua conexão e confira antes de repetir.";

/** The next change of the customer runs `meanwhile`, which may send it to the API, and the page gets no answer. */
async function loseNextAnswer(page: Page, id: string, meanwhile: (sendIt: () => Promise<void>) => Promise<void>) {
  let isLost = false;
  await page.route(
    (url) => url.pathname === `/api/contacts/${id}`,
    async (route) => {
      if (route.request().method() !== "PATCH" || isLost) return route.continue();
      isLost = true;
      await meanwhile(async () => {
        expect((await route.fetch()).status()).toBe(200);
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
    await loseNextAnswer(page, id, (sendIt) => sendIt());
    await save();
    await expect(saved).toBeVisible();
    await expect(sheet).toHaveCount(0);
    await expect(heading(page, "Bia Inventada de Tal")).toBeVisible();
    expect(await read(id)).toMatchObject({ name: "Bia Inventada de Tal" });
  });

  await test.step("not saved: the doubt stays with what was typed, and the next try saves", async () => {
    const { id, sheet, save } = await rename("Caio Inventado", "Caio Inventado de Tal");
    await loseNextAnswer(page, id, async () => {});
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
    await loseNextAnswer(page, id, async (sendIt) => {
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
    await loseNextAnswer(page, id, () => renameOnPhone(id, "Eva Inventada de Tal"));
    await save();
    await expect(saved).toBeVisible();
    await expect(sheet).toHaveCount(0);
    await expect(heading(page, "Eva Inventada de Tal")).toBeVisible();
  });
});
