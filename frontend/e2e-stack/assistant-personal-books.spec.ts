import type { BrowserContext } from "@playwright/test";
import { accountOf, ask, readChat, turn, withTheKey } from "./assistant";
import { createBook } from "./finance";
import { linkConversation, storeConversation } from "./stack";
import { auditRecords, expect, get, joinAccount, send, signUpAgency, signUpOwner, test, type Schemas } from "./test";

test.describe.configure({ timeout: 180_000 });

const entity = "finance.assistant_personal_books";
const open = ["open", null];
const closed = ["read_only", "personal_book"];

const choosePersonal = (context: BrowserContext, enabled: boolean) =>
  ask(withTheKey, context, "PUT", "/assistant/personal-books", { enabled });

async function turnPersonal(owner: BrowserContext, enabled: boolean) {
  const { status, body } = await choosePersonal(owner, enabled);
  expect(status, JSON.stringify(body)).toBe(200);
  expect(body!.data!.personal_books).toEqual({ exists: true, enabled });
}

const personalOf = async (context: BrowserContext) => (await readChat(context)).personal_books;
const memberOf = async (context: BrowserContext) =>
  (await get<Schemas["MemberDto"][]>(context, "/members?per_page=100")).find(({ is_current_user }) => is_current_user)!.id;

/** A conversation of this person that read that book. */
async function conversationAbout(context: BrowserContext, bookId: string) {
  const id = storeConversation(await accountOf(context), await memberOf(context), "Quanto gastei?", "R$ 100,00");
  linkConversation(id, "book", bookId);
  return id;
}

/** The same in the list and in the conversation, whose messages stay there to read. */
async function stateOf(context: BrowserContext, id: string) {
  const path = "/assistant/conversations";
  const listed = await ask<Schemas["ConversationDto"][]>(withTheKey, context, "GET", path);
  const { body } = await ask<Schemas["ConversationDetailDto"]>(withTheKey, context, "GET", `${path}/${id}`);
  const { status, read_only_reason, messages } = body!.data!;
  expect(listed.body!.data!.find((one) => one.id === id)).toMatchObject({ status, read_only_reason });
  expect(messages).toHaveLength(2);
  return [status, read_only_reason];
}

for (const { kind, signUpWith } of [
  { kind: "an individual account", signUpWith: signUpOwner },
  { kind: "an agency", signUpWith: signUpAgency },
]) {
  test(`in ${kind}, the personal books stay out of the chat until the owner turns them on, only for themselves`, async ({
    context,
    newContext,
  }) => {
    await signUpWith(context, "Ana");
    const davi = await newContext();
    await joinAccount(context, davi, "Davi", "admin");
    const { text_version } = await readChat(context);

    await test.step("off by default, and only with the chat on", async () => {
      expect(await personalOf(context)).toEqual({ exists: false, enabled: false });
      expect((await choosePersonal(context, true)).status).toBe(409);
      await turn(context, true, text_version);
      expect(await personalOf(context)).toEqual({ exists: false, enabled: false });
    });

    const [company, personal] = [await createBook(context, "Empresa", "business"), await createBook(context, "Particular", "personal")];
    expect(await personalOf(context)).toEqual({ exists: true, enabled: false });

    // Davi opens both books on the screen, and still the chat of Davi never reads the personal one.
    const daviId = await memberOf(davi);
    await send(context, "PATCH", `/members/${daviId}`, { role: "admin", finance_granted: true });
    const books = await get<Schemas["BookDto"][]>(context, "/finance/books");
    for (const { id, name, version } of books) {
      await send(context, "PUT", `/finance/books/${id}`, { name, version, member_ids: [daviId] });
    }
    expect((await get<Schemas["BookDto"][]>(davi, "/finance/books")).map(({ id }) => id).sort()).toEqual([company.id, personal.id].sort());

    const ofAna = await conversationAbout(context, personal.id);
    const ofDavi = await conversationAbout(davi, personal.id);
    const aboutCompany = [
      { context, id: await conversationAbout(context, company.id) },
      { context: davi, id: await conversationAbout(davi, company.id) },
    ];

    async function expectOnlyTheOwnerHas(enabled: boolean) {
      expect(await personalOf(context)).toEqual({ exists: true, enabled });
      expect(await stateOf(context, ofAna)).toEqual(enabled ? open : closed);
      expect(await personalOf(davi)).toBeNull();
      expect(await stateOf(davi, ofDavi)).toEqual(closed);
      for (const { context, id } of aboutCompany) expect(await stateOf(context, id)).toEqual(open);
    }

    await test.step("an admin neither turns them on nor off", async () => {
      await expectOnlyTheOwnerHas(false);
      expect((await choosePersonal(davi, true)).status).toBe(403);
      await expectOnlyTheOwnerHas(false);
      await turnPersonal(context, true);
      expect((await choosePersonal(davi, false)).status).toBe(403);
      await expectOnlyTheOwnerHas(true);
    });

    await test.step("turned off, the conversation can only be read", async () => {
      await turnPersonal(context, false);
      // Again, from another tab: nothing changes.
      await turnPersonal(context, false);
      await expectOnlyTheOwnerHas(false);
    });

    await test.step("turning the chat off turns them off, and with the chat on again the owner chooses again", async () => {
      await turnPersonal(context, true);
      await expectOnlyTheOwnerHas(true);
      await turn(context, false, text_version);
      await expectOnlyTheOwnerHas(false);
      expect((await choosePersonal(context, true)).status).toBe(409);
      await turnPersonal(context, false);
      await turn(context, true, text_version);
      await expectOnlyTheOwnerHas(false);
      await turnPersonal(context, true);
      await expectOnlyTheOwnerHas(true);
    });

    await test.step("the owner reads each choice in the audit, and the admin does not learn that there was one", async () => {
      const recorded = async () => (await auditRecords(context)).filter((record) => record.entity === entity);
      await expect.poll(async () => (await recorded()).length).toBeGreaterThanOrEqual(4);
      // What ended with the chat has only the record of the chat.
      expect((await recorded()).map(({ changes }) => changes).toReversed()).toEqual([true, false, true, true].map((enabled) => ({ enabled })));
      const [{ id }] = await recorded();
      expect((await ask(withTheKey, context, "GET", `/audit-records/${id}`)).status).toBe(200);

      const seen = await auditRecords(davi);
      expect(seen.map((record) => record.entity)).toContain("assistant.settings");
      expect(JSON.stringify(seen)).not.toContain("personal_books");
      expect(await get(davi, `/audit-records?entity=${entity}`)).toEqual([]);
      expect((await ask(withTheKey, davi, "GET", `/audit-records/${id}`)).status).toBe(404);
    });
  });
}

test("the choice of one owner opens nothing in another account", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const eva = await newContext();
  await signUpOwner(eva, "Eva");
  for (const owner of [context, eva]) {
    await turn(owner, true, (await readChat(owner)).text_version);
    await createBook(owner, "Particular", "personal");
  }
  await turnPersonal(context, true);
  expect(await personalOf(context)).toEqual({ exists: true, enabled: true });
  expect(await personalOf(eva)).toEqual({ exists: true, enabled: false });
});
