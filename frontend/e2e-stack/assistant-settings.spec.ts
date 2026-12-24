import type { BrowserContext } from "@playwright/test";
import { accountOf, ask, choose, readChat, turn, withoutTheKey, withTheKey, type Chat } from "./assistant";
import { listedApiUrl, openChatTo, publishChatText, serviceLogs } from "./stack";
import { auditRecords, expect, joinAccount, signUpAgency, signUpOwner, test } from "./test";

test.describe.configure({ timeout: 180_000 });

const nobody = "00000000-0000-7000-8000-000000000000";

const accept = async (context: BrowserContext, text_version: number) =>
  (await ask(withTheKey, context, "POST", "/assistant/acceptances", { text_version })).status;

/** Every route answers as if the chat did not exist, also to a body that is wrong. */
async function expectNoChat(api: string, context: BrowserContext, text_version: number) {
  for (const [method, path, data] of [
    ["GET", "/assistant"],
    ["PUT", "/assistant", { enabled: true, text_version }],
    ["PUT", "/assistant", { enabled: false, text_version }],
    ["PUT", "/assistant", { enabled: "x" }],
    ["PUT", "/assistant/personal-books", { enabled: true }],
    ["PUT", "/assistant/personal-books", { enabled: "x" }],
    ["POST", "/assistant/acceptances", { text_version }],
    ["POST", "/assistant/acceptances", []],
  ] as const) {
    const { status, body } = await ask(api, context, method, path, data);
    expect([status, body?.error?.code], `${method} ${path} ${JSON.stringify(data)}`).toEqual([404, "not_found"]);
  }
}

const recorded = async (owner: BrowserContext, entity: "assistant.settings" | "assistant.acceptance") =>
  (await auditRecords(owner)).filter((record) => record.entity === entity);

/** Turned on or off, oldest first. */
const choices = async (owner: BrowserContext) =>
  (await recorded(owner, "assistant.settings")).map(({ changes }) => (changes as { enabled: unknown }).enabled).toReversed();

test("without the key the chat does not exist, not even where it was turned on", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const eva = await newContext();
  await signUpOwner(eva, "Eva");
  const { text_version } = await readChat(context);
  await turn(context, true, text_version);
  expect(await accept(context, text_version)).toBe(204);
  const before = await readChat(context);
  expect(before).toMatchObject({ status: "on", text_version, accepted: true, can_manage: true });
  // Another account of the same server.
  expect(await readChat(eva)).toMatchObject({ status: "off", text_version, accepted: false, can_manage: true });

  await expectNoChat(withoutTheKey, context, text_version);
  expect(await readChat(context)).toEqual(before);
  expect(serviceLogs("api-agency")).not.toContain("not-a-key-of-the-tests");
});

test("an account out of the list has no chat, and one taken out of it loses the chat it had", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const eva = await newContext();
  await signUpOwner(eva, "Eva");
  const [ofAna, ofEva] = [await accountOf(context), await accountOf(eva)];
  const { text_version } = await readChat(context);
  for (const owner of [context, eva]) await expectNoChat(listedApiUrl, owner, text_version);

  openChatTo(nobody, ofAna);
  const { status } = await choose(context, true, text_version, listedApiUrl);
  expect(status).toBe(200);
  expect((await readChat(context, listedApiUrl)).status).toBe("on");
  await expectNoChat(listedApiUrl, eva, text_version);

  openChatTo(ofEva);
  await expectNoChat(listedApiUrl, context, text_version);
  expect(await readChat(eva, listedApiUrl)).toMatchObject({ status: "off", text_version, accepted: false, can_manage: true });
});

test("only the owner turns the chat on, and each person accepts for themselves", async ({ context, newContext }) => {
  await signUpAgency(context, "Ana");
  const [davi, bruno] = [await newContext(), await newContext()];
  await joinAccount(context, davi, "Davi", "admin");
  await joinAccount(context, bruno, "Bruno", "broker");
  const others = [davi, bruno];
  const { text_version } = await readChat(context);
  const shown = (status: Chat["status"], accepted: boolean, can_manage: boolean) => ({ status, text_version, accepted, can_manage });

  await test.step("it starts off, and nobody else turns it on or accepts before", async () => {
    expect(await readChat(context)).toMatchObject(shown("off", false, true));
    for (const person of others) {
      expect(await readChat(person)).toMatchObject(shown("off", false, false));
      expect((await choose(person, true, text_version)).status).toBe(403);
      expect(await accept(person, text_version)).toBe(409);
    }
    expect((await choose(context, true, text_version + 1)).status).toBe(409);
    expect(await readChat(context)).toMatchObject(shown("off", false, true));
  });

  await test.step("the owner turns it on for the account, and accepts for nobody", async () => {
    await turn(context, true, text_version);
    expect(await readChat(context)).toMatchObject(shown("on", false, true));
    for (const person of others) {
      expect(await readChat(person)).toMatchObject(shown("on", false, false));
      expect((await choose(person, false, text_version)).status).toBe(403);
    }
  });

  await test.step("one accepts, and only that one has accepted", async () => {
    expect(await accept(bruno, text_version + 1)).toBe(409);
    expect((await readChat(bruno)).accepted).toBe(false);
    expect(await Promise.all([accept(bruno, text_version), accept(bruno, text_version)])).toEqual([204, 204]);
    expect(await readChat(bruno)).toMatchObject(shown("on", true, false));
    for (const person of [context, davi]) expect((await readChat(person)).accepted).toBe(false);
    for (const person of [context, davi]) expect(await accept(person, text_version)).toBe(204);
    for (const person of [context, ...others]) expect((await readChat(person)).accepted).toBe(true);
  });

  await test.step("the audit has one record of each acceptance, and none of what was refused", async () => {
    await expect.poll(async () => (await recorded(context, "assistant.acceptance")).length).toBeGreaterThanOrEqual(3);
    const accepted = await recorded(context, "assistant.acceptance");
    expect(accepted.map(({ changes }) => changes)).toEqual(Array(3).fill({ text_version }));
    expect(new Set(accepted.map(({ actor_id }) => actor_id)).size).toBe(3);
    expect((await recorded(context, "assistant.settings")).map(({ changes }) => changes)).toEqual([{ enabled: true, text_version }]);
  });
});

test("the assistant of an individual account does not turn the chat on or off, and accepts for themselves", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const clara = await newContext();
  await joinAccount(context, clara, "Clara", "assistant");
  const { text_version } = await readChat(clara);
  expect((await choose(clara, true, text_version)).status).toBe(403);
  expect(await accept(clara, text_version)).toBe(409);

  await turn(context, true, text_version);
  expect(await readChat(clara)).toMatchObject({ status: "on", text_version, accepted: false, can_manage: false });
  expect((await choose(clara, false, text_version)).status).toBe(403);
  expect(await accept(clara, text_version)).toBe(204);
  expect((await readChat(clara)).accepted).toBe(true);
  expect(await readChat(context)).toMatchObject({ status: "on", text_version, accepted: false, can_manage: true });
});

test("turning it off closes the chat at once for everybody, and keeps who had accepted", async ({ context, newContext }) => {
  await signUpAgency(context, "Ana");
  const [bruno, davi] = [await newContext(), await newContext()];
  await joinAccount(context, bruno, "Bruno", "broker");
  await joinAccount(context, davi, "Davi", "admin");
  const { text_version } = await readChat(context);
  await turn(context, true, text_version);
  expect(await accept(bruno, text_version)).toBe(204);

  await turn(context, false, text_version);
  for (const person of [context, bruno, davi]) expect((await readChat(person)).status).toBe("off");
  for (const person of [bruno, davi]) expect(await accept(person, text_version)).toBe(409);
  // Again, from another tab: nothing changes.
  await turn(context, false, text_version);

  await turn(context, true, text_version);
  expect(await readChat(bruno)).toMatchObject({ status: "on", accepted: true });
  expect(await readChat(davi)).toMatchObject({ status: "on", accepted: false });
  await expect.poll(() => choices(context)).toEqual([true, false, true]);
});

test("a new text stops the chat until the owner accepts it, and then each person again", async ({ context, newContext }) => {
  await signUpAgency(context, "Ana");
  const bruno = await newContext();
  await joinAccount(context, bruno, "Bruno", "broker");
  const people = [context, bruno];
  const { text_version } = await readChat(context);
  await turn(context, true, text_version);
  for (const person of people) expect(await accept(person, text_version)).toBe(204);

  publishChatText(await accountOf(context));
  for (const person of people) {
    expect(await readChat(person)).toMatchObject({ status: "new_text", text_version, accepted: false });
    expect(await accept(person, text_version)).toBe(409);
  }
  expect((await choose(bruno, true, text_version)).status).toBe(403);
  // A tab that still shows the other text.
  expect((await choose(context, true, text_version + 1)).status).toBe(409);
  expect((await readChat(bruno)).status).toBe("new_text");

  // The owner may turn it off without accepting the new one.
  await turn(context, false, text_version + 1);
  expect((await readChat(bruno)).status).toBe("off");

  await turn(context, true, text_version);
  for (const person of people) expect(await readChat(person)).toMatchObject({ status: "on", accepted: false });
  expect(await accept(bruno, text_version)).toBe(204);
  expect((await readChat(bruno)).accepted).toBe(true);
  expect((await readChat(context)).accepted).toBe(false);
});
