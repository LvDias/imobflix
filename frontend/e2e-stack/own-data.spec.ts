import { readFile } from "node:fs/promises";
import { databaseDump, emailCode, serviceLogs, takeMail, webUrl } from "./stack";
import { button, expect, get, heading, joinAccount, newPerson, send, shownAccount, signUpOwner, test, type Schemas } from "./test";

// The files of the copy are stored without compression, so their text is readable in the .zip itself.
test("a person downloads what is of them, hears about it and finds it in the record", async ({ page, context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const biaContext = await newContext();
  const bia = await joinAccount(context, biaContext, "Bia", "broker");
  await send(context, "PUT", "/profile/bank-details", { version: 0, bank_name: "Banco Reservado", bank_account: "98765-4" });
  const photo = await context.request.put("/api/profile/photo", {
    data: Buffer.concat([Buffer.from([0xff, 0xd8, 0xff, 0xe0]), Buffer.from("foto inventada")]),
    headers: { "Content-Type": "image/jpeg", Origin: webUrl, ...(await shownAccount(context)) },
  });
  expect(photo.status()).toBe(200);

  await page.goto("/configuracoes/seguranca");
  await button(page, "Baixar meus dados").click();
  await page.getByLabel("Senha atual").fill("senha errada");
  await button(page, "Baixar arquivo").click();
  await expect(page.getByText("Senha incorreta.")).toBeVisible();
  await page.getByLabel("Senha atual").fill(ana.password);
  const saved = page.waitForEvent("download");
  await button(page, "Baixar arquivo").click();
  const file = await saved;
  await expect(page.getByText("Arquivo baixado. Avisamos no seu e-mail.")).toBeVisible();

  expect(file.suggestedFilename()).toBe("meus-dados-imobflix.zip");
  const content = (await readFile(await file.path())).toString();
  for (const own of ["meus-dados.html", "dados.json", "foto.jpg", "foto inventada", ana.email, ana.cpf, "98765-4"]) {
    expect(content).toContain(own);
  }
  for (const hidden of [bia.email, bia.cpf, bia.name, ana.password, "$argon2"]) expect(content).not.toContain(hidden);
  expect(await takeMail(ana.email, "Uma cópia dos seus dados foi baixada")).toContain("Se não foi você, troque a senha agora");
  expect(serviceLogs("api")).not.toContain("98765-4");

  await page.goto("/configuracoes/seguranca/atividade");
  await expect(heading(page, "Atividade de segurança")).toBeVisible();
  await expect(page.getByText("Cópia dos seus dados baixada")).toHaveCount(1);
  expect(databaseDump()).not.toContain("meus-dados.html");
  const events = await get<Schemas["SecurityEventDto"][]>(biaContext, "/me/security-events?per_page=100");
  expect(events.map(({ event }) => event)).not.toContain("data_downloaded");

  await test.step("after the e-mail changed, the next copy waits a day", async () => {
    const email = newPerson("Ana").email;
    await send(context, "PUT", "/contact-changes/email", { email, current_password: ana.password });
    await send(context, "POST", "/contact-changes/email/confirm", { code: await emailCode(email) });
    await page.goto("/configuracoes/seguranca");
    await button(page, "Baixar meus dados").click();
    await expect(page.getByText(/^Disponível a partir de \d{2}\/\d{2}\/\d{4} \d{2}:\d{2}\.$/)).toBeVisible();
    await expect(page.getByLabel("Senha atual")).toHaveCount(0);
  });
});
