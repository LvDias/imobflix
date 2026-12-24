import type { BrowserContext } from "@playwright/test";
import { agencyApiUrl, countMail, databaseDump, emailCode, emailLink, expireInvitation, resetLimits, takeMail, webUrl, whatsAppCode } from "./stack";
import { call, expect, get, newPerson, newPhone, send, signUpBody, signUpOwner, test, type Person, type Schemas } from "./test";

/** The API with SIGN_UP_OPEN=false, over the same database and cookies as the open one behind the web. */
async function closed(context: BrowserContext, method: string, path: string, data?: unknown, headers?: Record<string, string>) {
  const response = await context.request.fetch(`${agencyApiUrl}${path}`, { method, data, headers: { Origin: webUrl, ...headers } });
  const text = await response.text();
  return { status: response.status(), cookie: response.headers()["set-cookie"], body: text ? JSON.parse(text) : undefined };
}

const refusal = {
  status: 403,
  cookie: undefined,
  body: {
    error: {
      code: "sign_up_closed",
      message: "O cadastro está fechado no momento. Se você recebeu um convite, abra o link do e-mail neste navegador.",
      field: null,
    },
  },
};
const signUpClosed = (context: BrowserContext, person: Person) => closed(context, "POST", "/sign-ups", signUpBody(person));

async function invite(owner: BrowserContext, email: string) {
  const { id } = await send<Schemas["InvitationDto"]>(owner, "POST", "/invitations", { email, role: "broker" });
  return { id, token: await invitationToken(email) };
}
const invitationToken = async (email: string) =>
  new URL(await emailLink(email, "Você recebeu um convite no Imobflix")).hash.replace("#token=", "");
const open = async (context: BrowserContext, token: string) =>
  expect((await closed(context, "POST", "/opened-invitation", { token })).status).toBe(200);

async function confirmClosed(context: BrowserContext, { email, phone }: Pick<Person, "email" | "phone">) {
  expect((await closed(context, "POST", "/sign-ups/current/email/confirm", { code: await emailCode(email) })).status).toBe(200);
  const done = await closed(context, "POST", "/sign-ups/current/phone/confirm", { code: await whatsAppCode(phone) });
  expect([done.status, done.body.data?.completed], JSON.stringify(done.body)).toEqual([200, true]);
}

test("closed, a free e-mail and a used one get the same refusal, and nothing is kept or sent", async ({ context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const free = newPerson("Bruno");
  const used = { ...newPerson("Caio"), email: ana.email, phone: ana.phone };
  const notice = "Você já tem cadastro no Imobflix";
  const visitor = await newContext();
  expect(await get(visitor, "/sign-ups")).toEqual({ open: true });
  expect((await closed(visitor, "GET", "/sign-ups")).body).toEqual({ data: { open: false } });

  for (const headers of [undefined, { Cookie: "__Host-invitation=inventado" }]) {
    for (const person of [free, used, { ...free, email: "invalido" }]) {
      expect(await closed(visitor, "POST", "/sign-ups", signUpBody(person), headers), person.email).toEqual(refusal);
    }
  }
  expect(databaseDump()).not.toContain(free.email);
  const sent = () =>
    Promise.all([countMail(free.email, "Imobflix"), countMail(ana.email, notice), countMail(`55${free.phone}@whatsapp.localhost`, "WhatsApp para")]);
  expect(await sent()).toEqual([0, 0, 0]);

  await test.step("the same forms are taken by the open one, which does not tell them apart either", async () => {
    resetLimits(); // the e-mail and the number of Ana got a code seconds ago
    const answers = [];
    for (const person of [free, used]) {
      const { status, body } = await call<Schemas["SignUpResponse"]>(await newContext(), "POST", "/sign-ups", signUpBody(person));
      answers.push([status, body.data?.email.state, body.data?.phone.state, body.data?.completed]);
    }
    expect(answers).toEqual([[201, "code_sent", "code_sent", false], [201, "code_sent", "code_sent", false]]);
    await expect.poll(sent).toEqual([1, 1, 1]);
  });
});

test("closed, whoever was invited signs up with that e-mail, in that browser, and joins the account", async ({ context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const bruno = newPerson("Bruno");
  const { token } = await invite(context, bruno.email);
  const browser = await newContext();
  await open(browser, token);

  const wrongEmail = { code: "validation_error", field: "email", message: "Use o e-mail que recebeu o convite." };
  for (const email of [newPerson("Caio").email, ana.email]) {
    const { status, cookie, body } = await signUpClosed(browser, { ...bruno, email });
    expect({ status, cookie, body }, email).toEqual({ status: 422, cookie: undefined, body: { error: wrongEmail } });
  }
  expect(await signUpClosed(await newContext(), bruno)).toEqual(refusal);

  expect((await signUpClosed(browser, bruno)).status).toBe(201);
  await confirmClosed(browser, bruno);
  expect((await closed(browser, "POST", "/opened-invitation/accept")).status).toBe(200);
  const account = async (of: BrowserContext) => (await get<Schemas["CurrentUserDto"]>(of, "/me")).workspace;
  expect(await account(browser)).toMatchObject({ id: (await account(context))?.id, role: "broker" });

  const again = await newContext();
  expect((await closed(again, "POST", "/opened-invitation", { token })).status).toBe(404);
  expect(await signUpClosed(again, newPerson("Davi"))).toEqual(refusal);
});

test("closed, an invitation cancelled, expired or replaced after it was opened lets nobody in", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const ends: Record<string, (id: string) => unknown> = {
    cancelled: (id) => send(context, "DELETE", `/invitations/${id}`),
    expired: expireInvitation,
    "sent again": (id) => send(context, "POST", `/invitations/${id}/resend`),
  };
  for (const [name, end] of Object.entries(ends)) {
    const person = newPerson("Bruno");
    const { id, token } = await invite(context, person.email);
    const browser = await newContext();
    await open(browser, token);
    await end(id);
    expect(await signUpClosed(browser, person), name).toEqual(refusal);
    if (name !== "sent again") continue;
    await open(browser, await invitationToken(person.email));
    expect((await signUpClosed(browser, person)).status, "the new link").toBe(201);
  }
});

test("closed, a sign-up already started goes on, and whoever has a login still gets in", async ({ context, newContext }) => {
  const ana = newPerson("Ana");
  expect((await call(context, "POST", "/sign-ups", signUpBody(ana))).status).toBe(201);
  const code = await emailCode(ana.email);

  await test.step("it cannot start again, but the one in progress is still there", async () => {
    expect(await signUpClosed(context, newPerson("Bruno"))).toEqual(refusal);
    expect(await closed(context, "GET", "/sign-ups/current")).toMatchObject({ status: 200, body: { data: { completed: false } } });
  });

  await test.step("the phone is corrected, both codes are confirmed and the account is created", async () => {
    const phone = newPhone();
    expect((await closed(context, "PUT", "/sign-ups/current/phone", { phone })).status).toBe(200);
    expect((await closed(context, "POST", "/sign-ups/current/email/confirm", { code })).status).toBe(200);
    const done = await closed(context, "POST", "/sign-ups/current/phone/confirm", { code: await whatsAppCode(phone) });
    expect([done.status, done.body.data?.completed], JSON.stringify(done.body)).toEqual([200, true]);
    const created = await closed(context, "POST", "/workspaces", { name: ana.account, document_type: "cpf", document: ana.cpf });
    expect(created.status, JSON.stringify(created.body)).toBe(201);
  });

  await test.step("sign-in and the recovery of the password stay open", async () => {
    const elsewhere = await newContext();
    expect((await closed(elsewhere, "POST", "/sign-in", { email: ana.email, password: ana.password })).status).toBe(200);
    expect((await get<Schemas["CurrentUserDto"]>(elsewhere, "/me")).workspace?.role).toBe("owner");
    expect((await closed(await newContext(), "POST", "/password-recoveries", { email: ana.email })).status).toBeLessThan(300);
    expect(await takeMail(ana.email, "Crie uma nova senha no Imobflix")).toContain("#token=");
  });
});
