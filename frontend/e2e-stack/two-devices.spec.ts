import type { Page } from "@playwright/test";
import { button, call, expect, get, newPhone, send, signUpOwner, test, type Schemas } from "./test";

/** The day in São Paulo, some days from now. */
const day = (after: number) =>
  new Intl.DateTimeFormat("sv-SE", { timeZone: "America/Sao_Paulo" }).format(Date.now() + after * 86_400_000);

test("a sheet left open does not undo what the other device changed in the follow-up", async ({ page, context, newContext }) => {
  const { email, password } = await signUpOwner(context, "Ana");
  const phone = await newContext();
  expect((await call(phone, "POST", "/sign-in", { email, password })).status).toBe(200);
  const onPhone = await phone.newPage();

  const [me] = await get<Schemas["MemberDto"][]>(context, "/members");
  const customer = await send<Schemas["ContactDto"]>(context, "POST", "/contacts", { name: "Bia Inventada", whatsapp: newPhone() });
  const followUp = { action: "Ligar", due_on: day(2), due_time: "09:30", assignee_id: me!.id, contact_id: customer.id };
  await send(context, "POST", "/follow-ups", followUp);
  const saved = async () => {
    const all = await get<Schemas["FollowUpDto"][]>(context, `/follow-ups?contact_id=${customer.id}`);
    expect(all).toHaveLength(1);
    return all[0];
  };
  const edit = async (where: Page) => {
    await button(where, "Editar: Ligar").click();
    const sheet = where.getByRole("dialog", { name: "Editar follow-up" });
    await expect(sheet.getByLabel("O que fazer?")).toHaveValue("Ligar");
    return sheet;
  };

  await page.goto("/agenda");
  const left = await edit(page);
  await expect(left.getByLabel("Data", { exact: true })).toHaveValue(day(2));

  await test.step("the phone moves it to another day", async () => {
    await onPhone.goto("/agenda");
    const sheet = await edit(onPhone);
    await sheet.getByLabel("Data", { exact: true }).fill(day(5));
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(onPhone.getByText(/^Follow-up salvo\./)).toBeVisible();
    await expect(sheet).toHaveCount(0);
    expect(await saved()).toMatchObject({ action: "Ligar", due_on: day(5) });
  });

  await test.step("the computer, with the old sheet, saves nothing, however many times", async () => {
    await left.getByLabel("O que fazer?").fill("Ligar com a tabela na mão");
    for (let time = 0; time < 2; time += 1) {
      const answer = page.waitForResponse((response) => response.request().method() === "PUT" && response.url().includes("/api/follow-ups/"));
      await left.getByRole("button", { name: "Salvar" }).click();
      expect((await answer).status()).toBe(409);
      await expect(left.getByRole("alert")).toContainText("Este follow-up mudou em outro lugar. Feche, confira e edite de novo.");
      await expect(left.getByLabel("O que fazer?")).toHaveValue("Ligar com a tabela na mão");
    }
    expect(await saved()).toMatchObject({ action: "Ligar", due_on: day(5) });
  });

  await test.step("closed and opened again, it has the new day and saves", async () => {
    await left.getByRole("button", { name: "Cancelar" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Descartar" }).click();
    await expect(left).toHaveCount(0);
    await expect(page.locator(`time[datetime="${day(5)}"]`)).toBeVisible();
    const sheet = await edit(page);
    await expect(sheet.getByLabel("Data", { exact: true })).toHaveValue(day(5));
    await sheet.getByLabel("O que fazer?").fill("Ligar com a tabela na mão");
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(sheet).toHaveCount(0);
    const now = await saved();
    expect(now).toMatchObject({ action: "Ligar com a tabela na mão", due_on: day(5), assignee: { id: me!.id } });
    expect(now?.due_time).toMatch(/^09:30/);
  });
});
