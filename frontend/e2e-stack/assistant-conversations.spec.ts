import { randomUUID } from "node:crypto";
import type { BrowserContext } from "@playwright/test";
import { accountOf, ask, readChat, turn, withoutTheKey, withTheKey } from "./assistant";
import { anonymizedEarlier, databaseDump, linkConversation, publishChatText, storeConversation } from "./stack";
import { auditRecords, expect, get, joinAccount, newPerson, newPhone, send, signUpAgency, signUpOwner, test, type Schemas } from "./test";

test.describe.configure({ timeout: 180_000 });

type Listed = Schemas["ConversationDto"];
type Detail = Schemas["ConversationDetailDto"];

const path = "/assistant/conversations";

async function list(context: BrowserContext, query = "") {
  const { status, body } = await ask<Listed[]>(withTheKey, context, "GET", `${path}${query}`);
  expect(status, JSON.stringify(body)).toBe(200);
  const { data, meta } = body as Schemas["ConversationListResponse"];
  return { ids: data.map(({ id }) => id), total: meta.total };
}

/** Who said what, in the order of the conversation. */
async function open(context: BrowserContext, id: string) {
  const { status, body } = await ask<Detail>(withTheKey, context, "GET", `${path}/${id}`);
  expect(status, JSON.stringify(body)).toBe(200);
  expect(body!.data).toMatchObject({ id, status: "open" });
  return body!.data!.messages.map(({ author, text }) => [author, text]);
}

const erase = async (context: BrowserContext, id: string) => (await ask(withTheKey, context, "DELETE", `${path}/${id}`)).status;

/** The answer is the one of a conversation that never existed. */
async function expectNotFound(context: BrowserContext, id: string, api = withTheKey) {
  for (const method of ["GET", "DELETE"]) {
    const never = await ask(api, context, method, `${path}/${randomUUID()}`);
    expect([never.status, never.body?.error?.code]).toEqual([404, "not_found"]);
    expect(await ask(api, context, method, `${path}/${id}`), `${method} ${id}`).toEqual(never);
  }
}

/** Someone of an account whose chat is on, with what they wrote there. */
async function writer(context: BrowserContext, name: string) {
  const mark = `${name}-${randomUUID()}`;
  const me = (await get<Schemas["MemberDto"][]>(context, "/members?per_page=100")).find(({ is_current_user }) => is_current_user)!;
  const said = [["person", `Pergunta ${mark}`], ["assistant", `Resposta ${mark}`]];
  const id = storeConversation(await accountOf(context), me.id, ...said.map(([, text]) => text));
  return { context, member: me.id, mark, said, id };
}

test("each person lists, reads and erases only their own, and not even the owner sees another", async ({ context, newContext }) => {
  await signUpAgency(context, "Ana");
  const [davi, bruno] = [await newContext(), await newContext()];
  await joinAccount(context, davi, "Davi", "admin");
  await joinAccount(context, bruno, "Bruno", "broker");
  await turn(context, true, (await readChat(context)).text_version);
  const people = [await writer(context, "Ana"), await writer(davi, "Davi"), await writer(bruno, "Bruno")];

  for (const one of people) {
    for (const { id } of people.filter((other) => other !== one)) await expectNotFound(one.context, id);
  }
  // Nor did any of them erase what they tried to.
  for (const one of people) {
    expect(await list(one.context), one.mark).toEqual({ ids: [one.id], total: 1 });
    expect(await open(one.context, one.id)).toEqual(one.said);
  }

  await test.step("the last used comes first, page by page", async () => {
    const [, , { id: older, member }] = people;
    const newer = storeConversation(await accountOf(bruno), member, "Outra pergunta");
    expect(await list(bruno)).toEqual({ ids: [newer, older], total: 2 });
    expect(await list(bruno, "?per_page=1&page=2")).toEqual({ ids: [older], total: 2 });
    expect(await erase(bruno, newer)).toBe(204);
  });

  await test.step("erased for good, only that one", async () => {
    const [ana, , { id, mark }] = people;
    expect(databaseDump()).toContain(mark);
    expect(await erase(bruno, id)).toBe(204);
    await expectNotFound(bruno, id);
    expect(await list(bruno)).toEqual({ ids: [], total: 0 });
    const stored = databaseDump();
    expect(stored).not.toContain(mark);
    expect(stored).not.toContain(id);
    for (const other of people.filter((one) => one.id !== id)) expect(await open(other.context, other.id)).toEqual(other.said);
    expect(JSON.stringify(await auditRecords(ana.context))).not.toContain(id);
  });
});

test("while the chat is off or waits for a new text, each person still reads and erases their own", async ({ context, newContext }) => {
  await signUpAgency(context, "Ana");
  const bruno = await newContext();
  await joinAccount(context, bruno, "Bruno", "broker");
  const { text_version } = await readChat(context);
  await turn(context, true, text_version);
  const people = [await writer(context, "Ana"), await writer(bruno, "Bruno")];
  const [ofAna, ofBruno] = people;

  async function expectOnlyTheirOwn() {
    for (const { context, id, said } of people) {
      expect(await list(context)).toEqual({ ids: [id], total: 1 });
      expect(await open(context, id)).toEqual(said);
    }
    await expectNotFound(context, ofBruno.id);
    await expectNotFound(bruno, ofAna.id);
  }

  await test.step("a new text", async () => {
    publishChatText(await accountOf(context));
    expect((await readChat(bruno)).status).toBe("new_text");
    await expectOnlyTheirOwn();
  });

  await test.step("without the key there is no chat, and nothing stored is lost", async () => {
    const { status, body } = await ask(withoutTheKey, bruno, "GET", path);
    expect([status, body?.error?.code]).toEqual([404, "not_found"]);
    await expectNotFound(bruno, ofBruno.id, withoutTheKey);
    await expectOnlyTheirOwn();
  });

  await test.step("turned off", async () => {
    await turn(context, false, text_version);
    expect((await readChat(bruno)).status).toBe("off");
    await expectOnlyTheirOwn();
    for (const { context, id } of people) {
      expect(await erase(context, id)).toBe(204);
      expect(await list(context)).toEqual({ ids: [], total: 0 });
    }
  });
});

test("what someone wrote in one account does not follow them to another", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const clara = await newContext();
  await joinAccount(context, clara, "Clara", "assistant");
  await turn(context, true, (await readChat(context)).text_version);
  const before = await writer(clara, "Antes");
  await expectNotFound(context, before.id);
  expect(await list(clara)).toEqual({ ids: [before.id], total: 1 });
  expect(await open(clara, before.id)).toEqual(before.said);

  // shortcut: one account at a time, as this version allows. With several, add the two open at once.
  await send(context, "DELETE", `/members/${before.member}`);
  const { account: name, cpf: document } = newPerson("Clara");
  await send(clara, "POST", "/workspaces", { name, document_type: "cpf", document });
  expect(await list(clara)).toEqual({ ids: [], total: 0 });
  await expectNotFound(clara, before.id);

  const after = await writer(clara, "Depois");
  expect(await list(clara)).toEqual({ ids: [after.id], total: 1 });
  expect(await open(clara, after.id)).toEqual(after.said);
  expect(databaseDump()).toContain(before.mark);
  for (const { id } of [before, after]) await expectNotFound(context, id);
  expect(await list(context)).toEqual({ ids: [], total: 0 });
});

test("a deal with someone anonymized before the conversation does not stop it, and after it does", async ({ context }) => {
  await signUpOwner(context, "Ana");
  await turn(context, true, (await readChat(context)).text_version);
  const register = (name: string) => send<Schemas["ContactDto"]>(context, "POST", "/contacts", { name, whatsapp: newPhone() });
  const [davi, bia, rui] = [await register("Davi Inventado"), await register("Bia Inventada"), await register("Rui Inventado")];
  const { id: deal } = await send<{ id: string }>(context, "POST", "/deals", {
    contact_id: davi.id,
    intent: "buy",
    property_title: "Casa Inventada",
    value_cents: 30_000_000,
  });
  const { version } = await get<Schemas["DealDto"]>(context, `/deals/${deal}`);
  await send(context, "PATCH", `/deals/${deal}`, {
    version,
    parties: [
      { contact_id: davi.id, role: "buyer" },
      { contact_id: bia.id, role: "co_buyer" },
      { contact_id: rui.id, role: "co_buyer" },
    ],
  });
  const anonymize = ({ id, name }: Schemas["ContactDto"]) => send(context, "POST", `/contacts/${id}/anonymize`, { name });
  const about = async () => {
    const one = await writer(context, "Ana");
    linkConversation(one.id, "deal", deal);
    return one;
  };
  const statusOf = async ({ id }: { id: string }) => {
    const { body } = await ask<Listed[]>(withTheKey, context, "GET", path);
    const read = await ask<Detail>(withTheKey, context, "GET", `${path}/${id}`);
    const listed = body!.data!.find((one) => one.id === id)!.status;
    expect(read.body!.data!.status).toBe(listed);
    return [listed, read.body!.data!.messages.length];
  };

  const older = await about();
  expect(await statusOf(older)).toEqual(["open", 2]);
  await anonymize(bia);
  expect(await statusOf(older)).toEqual(["read_only", 2]);

  anonymizedEarlier(bia.id);
  const newer = await about();
  expect(await statusOf(newer)).toEqual(["open", 2]);
  await anonymize(rui);
  expect(await statusOf(newer)).toEqual(["read_only", 2]);
});
