import type { BrowserContext } from "@playwright/test";
import { emailLink, webUrl } from "./stack";
import {
  auditRecords,
  button,
  call,
  expect,
  get,
  heading,
  joinAccount,
  newPerson,
  newPhone,
  type Schemas,
  send,
  shownAccount,
  signUp,
  signUpAgency,
  signUpOwner,
  test,
} from "./test";

type Failure = Schemas["ErrorBody"];

const invited = "Você recebeu um convite no Imobflix";
const pending = async (context: BrowserContext) =>
  (await get<Schemas["InvitationDto"][]>(context, "/invitations")).map(({ email }) => email).sort();

async function invite(from: BrowserContext, name: string, role: Schemas["CreateInvitationBody"]["role"]) {
  const person = newPerson(name);
  await send(from, "POST", "/invitations", { email: person.email, role });
  return { person, link: await emailLink(person.email, invited) };
}

/** Members are listed without the e-mail to who does not manage them, so the name finds one. */
async function memberNamed(context: BrowserContext, name: string) {
  const member = (await get<Schemas["MemberDto"][]>(context, "/members")).find((member) => member.name === name);
  if (!member) throw new Error(`no member named ${name}`);
  return member.id;
}

for (const { how, isAgency, act } of [
  {
    how: "removed",
    isAgency: false,
    act: (owner: BrowserContext, id: string) => send(owner, "DELETE", `/members/${id}`),
  },
  {
    how: "made a broker",
    isAgency: false,
    act: (owner: BrowserContext, id: string) => send(owner, "PATCH", `/members/${id}`, { role: "broker" }),
  },
  // Nobody is removed from an agency yet, so only this one is possible there.
  {
    how: "made a broker in an agency",
    isAgency: true,
    act: (owner: BrowserContext, id: string) => send(owner, "PATCH", `/members/${id}`, { role: "broker" }),
  },
]) {
  test(`the invitations of an admin who is ${how} are worth nothing`, async ({ page, context, newContext }) => {
    await (isAgency ? signUpAgency : signUpOwner)(context, "Ana");
    const admin = await newContext();
    const davi = await joinAccount(context, admin, "Davi", "admin");
    const daviId = await memberNamed(context, davi.name);

    // The second address of Davi waits with the invitation already on the screen.
    const second = await invite(admin, "Segundo", "admin");
    const broker = await invite(admin, "Bruno", "broker");
    const ofOwner = await invite(context, "Carla", "broker");
    const [guest, late, carla] = [await newContext(), await newContext(), await newContext()];
    await signUp(guest, second.person);
    const waiting = await guest.newPage();
    await waiting.goto(second.link);
    await expect(button(waiting, "Aceitar convite")).toBeVisible();
    const all = [second, broker, ofOwner].map(({ person }) => person.email).sort();
    expect(await pending(context)).toEqual(all);

    await test.step("a change that keeps the role cancels nothing", async () => {
      await send(context, "PATCH", `/members/${daviId}`, { role: "admin", finance_granted: true });
      expect(await pending(context)).toEqual(all);
    });

    await act(context, daviId);

    await test.step("only the invitation of the owner is left, by the API and on the screen", async () => {
      expect(await pending(context)).toEqual([ofOwner.person.email]);
      await page.goto("/configuracoes/membros");
      await expect(page.getByText(ofOwner.person.email).filter({ visible: true })).toBeVisible();
      for (const { person } of [second, broker]) await expect(page.getByText(person.email)).toHaveCount(0);
    });

    await test.step("the account reads that each one was cancelled, by who changed the member", async () => {
      const { id: ana } = await get<Schemas["CurrentUserDto"]>(context, "/me");
      const cancelled = async () =>
        (await auditRecords(context))
          .filter(({ entity, action }) => entity === "invitation" && action === "deleted")
          .map(({ actor_id }) => actor_id);
      await expect.poll(cancelled).toEqual([ana, ana]);
    });

    await test.step("who was already on the page does not get in", async () => {
      const terms = waiting.getByRole("checkbox");
      if (isAgency) await terms.check();
      const answer = waiting.waitForResponse("**/api/opened-invitation/accept");
      await button(waiting, "Aceitar convite").click();
      expect((await answer).status()).toBe(404);
      await expect(heading(waiting, "Este convite não vale mais")).toBeVisible();
      expect((await get<Schemas["CurrentUserDto"]>(guest, "/me")).workspace ?? null).toBeNull();
    });

    await test.step("nor who opens the link later", async () => {
      for (const { link } of [second, broker]) {
        const token = new URL(link).hash.replace("#token=", "");
        expect((await call(late, "POST", "/opened-invitation", { token })).status).toBe(404);
      }
    });

    await test.step("being an admin again brings no invitation back", async () => {
      if (how === "removed") return;
      await send(context, "PATCH", `/members/${daviId}`, { role: "admin" });
      expect(await pending(context)).toEqual([ofOwner.person.email]);
    });

    await test.step("the invitation of the owner still lets its person in", async () => {
      await signUp(carla, ofOwner.person);
      const entering = await carla.newPage();
      await entering.goto(ofOwner.link);
      if (isAgency) await entering.getByRole("checkbox").check();
      await button(entering, "Aceitar convite").click();
      await expect.poll(async () => (await get<Schemas["CurrentUserDto"]>(carla, "/me")).workspace?.role).toBe("broker");
      const names = (await get<Schemas["MemberDto"][]>(context, "/members")).map(({ name }) => name);
      expect(names).toContain(ofOwner.person.name);
      for (const { person } of [second, broker]) expect(names).not.toContain(person.name);
    });
  });
}

/** FILE_UPLOADS_PER_PERSON_PER_DAY of the stack; the default, and the limit of the account, are of the tests of the API. */
const perDay = 30;

async function sendBytes(context: BrowserContext, method: "post" | "put", path: string, name: string, data: Buffer) {
  const response = await context.request[method](`${webUrl}/api${path}`, {
    headers: { Origin: webUrl, ...(await shownAccount(context)), "X-File-Name": name, "Content-Type": "application/octet-stream" },
    data,
  });
  const body = JSON.parse((await response.text()) || "{}") as Partial<Failure>;
  return { status: response.status(), code: body.error?.code, retryAfter: Number(response.headers()["retry-after"]) };
}
const sendFile = (context: BrowserContext, contactId: string, name: string) =>
  sendBytes(context, "post", `/contact-documents?kind=other&contact_id=${contactId}`, name, Buffer.from(`%PDF-1.7 ${name}`));
const sendPhoto = (context: BrowserContext) => sendBytes(context, "put", "/profile/photo", "foto.png", Buffer.from("no image"));

test("who sends too many files is stopped, and nobody else is", async ({ page, context, newContext }) => {
  await signUpOwner(context, "Ana");
  const [helper, other] = [await newContext(), await newContext()];
  await joinAccount(context, helper, "Davi", "admin");
  await signUpOwner(other, "Outra");
  const register = async (from: BrowserContext, name: string) =>
    (await send<Schemas["ContactDto"]>(from, "POST", "/contacts", { name, whatsapp: newPhone() })).id;
  const filesOf = async (id: string) => (await get<unknown[]>(context, `/contact-documents?contact_id=${id}`)).length;

  const id = await register(context, "Cliente com arquivos");
  await test.step("the last one of the day enters, and the next is refused with the time to wait", async () => {
    for (let sent = 1; sent <= perDay; sent += 1) {
      expect((await sendFile(context, id, `arquivo-${sent}.pdf`)).status, `file ${sent}`).toBe(201);
    }
    const refused = await sendFile(context, id, "arquivo-a-mais.pdf");
    expect([refused.status, refused.code]).toEqual([429, "daily_limit_reached"]);
    expect(refused.retryAfter).toBeGreaterThan(0);
    expect(refused.retryAfter).toBeLessThanOrEqual(24 * 60 * 60);
    expect(await filesOf(id)).toBe(perDay);
  });

  await test.step("the profile photo counts together", async () => {
    const photo = await sendPhoto(context);
    expect([photo.status, photo.code]).toEqual([429, "daily_limit_reached"]);
  });

  await test.step("the screen says why, and the person goes on with everything else", async () => {
    await page.goto(`/clientes/${id}`);
    await page.getByLabel("Tipo do documento").selectOption({ label: "Contrato" });
    const [chooser] = await Promise.all([page.waitForEvent("filechooser"), button(page, "Escolher arquivo").click()]);
    await chooser.setFiles({ name: "contrato.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.7") });
    await expect(page.getByText("Você atingiu o limite de hoje. Tente de novo amanhã.")).toBeVisible();
    expect(await filesOf(id)).toBe(perDay);
    await register(context, "Cliente depois do limite");
  });

  await test.step("a colleague and another account still send theirs", async () => {
    expect((await sendFile(helper, await register(helper, "Cliente do Davi"), "do-davi.pdf")).status).toBe(201);
    expect((await sendFile(other, await register(other, "Cliente de fora"), "de-fora.pdf")).status).toBe(201);
  });
});
