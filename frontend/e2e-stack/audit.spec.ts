import { authenticator, databaseDump, emailCode, newCpf, resetLimits, serviceLogs, whatsAppCode } from "./stack";
import { auditRecords, button, call, expect, get, newPerson, signUp, signUpOwner, test } from "./test";

test("changes are audited masked, and no secret or personal data reaches the tables or the logs", async ({
  page,
  context,
  newContext,
}) => {
  const ana = await signUpOwner(context, "Ana");
  const next = newPerson("Nova");
  const guest = newPerson("Convidada");
  const pix = newCpf();
  const account = "98765432101";
  const run = async (method: string, path: string, data?: unknown) => {
    const { status, body } = await call<{ data: Record<string, never> }>(context, method, path, data);
    expect(status, `${method} ${path} ${JSON.stringify(body)}`).toBeLessThan(300);
    return body?.data;
  };

  const { emailChange, phoneChange, secret, recoveryCodes } = await test.step("a person uses the account", async () => {
    await run("PUT", "/profile/bank-details", {
      version: 0,
      bank_name: "Banco Exemplo",
      bank_branch: "0001",
      bank_account: account,
      bank_account_type: "checking",
      pix_key: { type: "cpf", value: pix },
    });
    await run("POST", "/profile/reveals", { field: "pix_key" });
    await run("POST", "/invitations", { email: guest.email, role: "assistant" });
    await run("PUT", "/contact-changes/email", { email: next.email, current_password: ana.password });
    const emailChange = await emailCode(next.email);
    await run("POST", "/contact-changes/email/confirm", { code: emailChange });
    await run("PUT", "/contact-changes/phone", { phone: next.phone, current_password: ana.password });
    const phoneChange = await whatsAppCode(next.phone);
    await run("POST", "/contact-changes/phone/confirm", { code: phoneChange });
    await run("PUT", "/password", { current_password: ana.password, password: next.password });
    const { secret } = await run("POST", "/two-factor", { current_password: next.password });
    const { recovery_codes: recoveryCodes } = await run("POST", "/two-factor/confirm", { code: await authenticator(secret)() });
    return { emailChange, phoneChange, secret: String(secret), recoveryCodes: recoveryCodes as string[] };
  });

  await test.step("an address already in use is refused", async () => {
    const again = await call(context, "POST", "/invitations", { email: guest.email, role: "assistant" });
    expect(again).toMatchObject({ status: 422, body: { error: { field: "email" } } });
    resetLimits(); // the number got a code seconds ago
    await expect(signUp(await newContext(), { ...newPerson("Carla"), phone: next.phone })).rejects.toThrow(/"field":"phone"/);
  });

  await test.step("a document in use is refused without saying why", async () => {
    const bruno = await newContext();
    await signUp(bruno, newPerson("Bruno"));
    const body = { name: "Outra conta", document_type: "cpf", document: ana.cpf };
    expect(await call(bruno, "POST", "/workspaces", body)).toMatchObject({
      status: 422,
      body: { error: { field: "document", message: "Não foi possível usar este documento. Fale com o suporte." } },
    });
  });

  const secrets = [ana.password, next.password, secret, ...recoveryCodes, ...recoveryCodes.map((code) => code.replaceAll("-", ""))];
  const phones = [ana.phone, next.phone];
  const personal = [ana.name, ana.email, next.email, guest.email, ...phones, ana.cpf, pix, account];

  await test.step("the screen shows every change, masked", async () => {
    const done = async () => (await auditRecords(context)).map(({ action, entity }) => `${action} ${entity}`);
    await expect.poll(async () => (await done()).length, { timeout: 20_000 }).toBe(9);
    expect.soft((await done()).toSorted()).toEqual([
      "created invitation",
      "created subscription",
      "created two_factor",
      "created workspace",
      "revealed profile",
      "updated profile",
      "updated user",
      "updated user",
      "updated user",
    ]);
    await page.goto("/configuracoes/auditoria");
    const details = button(page, /^Ver alterações/);
    await expect(details.first()).toBeVisible();
    while ((await details.count()) > 0) await details.first().click();
    const text = await page.getByRole("main").innerText();
    expect(text).toContain(`•••••••••${ana.cpf.slice(-2)}`);
    expect(text).toContain(`•••••••••${pix.slice(-2)}`);
    for (const value of [...secrets, ...personal]) expect(text).not.toContain(value);
  });

  await test.step("neither the outbox nor the audit table has the values, and no table has the secrets", async () => {
    const lines = databaseDump().split("\n");
    const events = lines.filter((line) => /^INSERT INTO (kernel\.outbox|audit\.records) /.test(line)).join("\n");
    expect(events).toContain("two_factor");
    for (const value of [...secrets, ...personal]) expect(events, value).not.toContain(value);
    const everything = lines.join("\n");
    for (const value of [...secrets, pix, account]) expect(everything, value).not.toContain(value);
    for (const code of [emailChange, phoneChange]) expect(everything).not.toMatch(new RegExp(`(?<![\\d.])${code}(?!\\d)`));
  });

  for (const service of ["api", "web", "caddy", "postgres"]) {
    await test.step(`the ${service} log has none of it`, async () => {
      const log = serviceLogs(service);
      for (const value of [...secrets, ...personal]) expect.soft(log.includes(value), value).toBe(false);
      for (const code of [emailChange, phoneChange]) expect(log).not.toMatch(new RegExp(`(?<![\\d.])${code}(?!\\d)`));
    });
  }

  await test.step("the masked profile still says what is saved", async () => {
    const profile = await get<{ private: Record<string, unknown> }>(context, "/profile");
    expect(profile.private).toMatchObject({ pix_key: { type: "cpf", ending: pix.slice(-2) } });
  });
});
