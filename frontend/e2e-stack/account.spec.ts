import { countMail, emailCode, takeMail } from "./stack";
import { call, expect, get, newPerson, send, signIn, signUpOwner, test, type Schemas } from "./test";

test("the e-mail changes only with the code, and the old address is told", async ({ context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const { email } = newPerson("Nova");
  const notice = "Seu e-mail foi alterado";
  const start = (current_password: string) => call(context, "PUT", "/contact-changes/email", { email, current_password });
  const other = await newContext();

  expect(await start("senha errada")).toMatchObject({ status: 422, body: { error: { field: "current_password" } } });
  expect((await start(ana.password)).status).toBe(200);
  const code = await emailCode(email);
  expect((await call(other, "POST", "/sign-in", { email, password: ana.password })).status).toBe(401);
  expect(await countMail(ana.email, notice)).toBe(0);

  expect(await send(context, "POST", "/contact-changes/email/confirm", { code })).toMatchObject({ email });
  expect(await takeMail(ana.email, notice)).not.toContain(email);
  expect(await countMail(email, notice)).toBe(0);
  expect((await call(other, "POST", "/sign-in", ana)).status).toBe(401);
  expect((await call(other, "POST", "/sign-in", { email, password: ana.password })).status).toBe(200);
});

test("sessions end one by one or all at once, on the next request", async ({ page, context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const other = await newContext();
  const otherPage = await other.newPage();
  const signInOther = async () => {
    await otherPage.goto("/entrar");
    await signIn(otherPage, ana);
    await expect(otherPage).toHaveURL("/");
  };
  await signInOther();
  await page.goto("/");

  const sessions = await get<Schemas["SessionDto"][]>(context, "/sessions");
  expect(sessions).toHaveLength(2);
  await send(context, "DELETE", `/sessions/${sessions.find(({ current }) => !current)?.id}`);
  expect((await call(other, "GET", "/me")).status).toBe(401);
  expect((await call(context, "GET", "/me")).status).toBe(200);

  await signInOther();
  expect((await call(context, "DELETE", "/sessions")).status).toBe(204);
  for (const ended of [context, other]) {
    expect((await call(ended, "GET", "/me")).status).toBe(401);
    expect((await call(ended, "POST", "/sessions/refresh")).status).toBe(401);
  }
  for (const ended of [page, otherPage]) {
    await ended.goto("/configuracoes/perfil");
    await expect(ended).toHaveURL(/\/entrar\?/);
  }
});

test("the marketing consent starts refused, and is given and withdrawn at any time", async ({ context }) => {
  await signUpOwner(context, "Ana");
  expect(await get(context, "/marketing-consent")).toMatchObject({ granted: false });
  const outdated = await call(context, "PUT", "/marketing-consent", { granted: true, version: "0.0" });
  expect(outdated.status).toBe(422);
  const given = await send(context, "PUT", "/marketing-consent", { granted: true, version: "0.1" });
  expect(given).toMatchObject({ granted: true, version: "0.1", granted_at: expect.any(String) });
  await send(context, "PUT", "/marketing-consent", { granted: false, version: "0.1" });
  expect(await get(context, "/marketing-consent")).toMatchObject({ granted: false });
});
