import { authenticator, databaseDump, emailCode, newCpf, resetLimits, serviceLogs, whatsAppCode } from "./stack";
import { auditRecords, button, call, expect, get, newPerson, signUp, signUpOwner, test, type Schemas } from "./test";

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

  await test.step("the screen shows every change of the account, masked, and the person has the rest", async () => {
    const done = async () => (await auditRecords(context)).map(({ action, entity }) => `${action} ${entity}`);
    await expect.poll(async () => (await done()).length, { timeout: 20_000 }).toBe(3);
    expect.soft((await done()).toSorted()).toEqual([
      "created invitation",
      "created subscription",
      "created workspace",
    ]);
    const own = await get<Schemas["SecurityEventDto"][]>(context, "/me/security-events");
    expect.soft(own.map(({ event }) => event as string)).toEqual([
      "two_factor_enabled",
      "password_changed",
      "phone_changed",
      "email_changed",
      "profile_revealed",
      "bank_details_changed",
      "session_started",
    ]);
    await page.goto("/configuracoes/auditoria");
    const details = button(page, /^Ver alterações/);
    await expect(details.first()).toBeVisible();
    while ((await details.count()) > 0) await details.first().click();
    const text = await page.getByRole("main").innerText();
    expect(text).toContain(`•••••••••${ana.cpf.slice(-2)}`);
    for (const value of [...secrets, ...personal]) expect(text).not.toContain(value);
  });

  await test.step("neither the outbox nor the records have the values, and no table has the secrets", async () => {
    const lines = databaseDump().split("\n");
    const events = lines.filter((line) => /^INSERT INTO (kernel\.outbox|audit\.records|auth\.person_events) /.test(line)).join("\n");
    expect(events).toContain("two_factor_enabled");
    expect(events).toContain("invitation");
    for (const value of [...secrets, ...personal]) expect(events, value).not.toContain(value);
    // The outbox keeps what it sent, so an event still on its way to the audit is here too.
    const { id } = await get<{ id: string }>(context, "/me");
    const queued = lines.filter((line) => line.startsWith("INSERT INTO kernel.outbox ") && line.includes(id));
    expect(queued, "the workspace and the invitation").toHaveLength(2);
    const everything = lines.filter((line) => !line.includes("._sqlx_migrations ")).join("\n");
    for (const value of [...secrets, pix, account]) expect(everything, value).not.toContain(value);
    // A code is a word of its own: the same six digits do turn up inside a hash, an id or the time a migration took.
    for (const code of [emailChange, phoneChange]) expect(everything).not.toMatch(new RegExp(`(?<![\\da-f.-])${code}(?![\\da-f-])`, "i"));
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
