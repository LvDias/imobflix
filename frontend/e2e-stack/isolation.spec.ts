import type { BrowserContext } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { auditRecords, call, expect, get, newPerson, signUpOwner, test } from "./test";

type Schemas = components["schemas"];

/** What one account can see: compared before and after the other account tries to change it. */
async function snapshot(context: BrowserContext) {
  return {
    me: await get<Schemas["CurrentUserDto"]>(context, "/me"),
    members: await get<Schemas["MemberDto"][]>(context, "/members"),
    invitations: await get<Schemas["InvitationDto"][]>(context, "/invitations"),
    sessions: await get<Schemas["SessionDto"][]>(context, "/sessions"),
    profile: await get<Schemas["ProfileDto"]>(context, "/profile"),
    subscription: await get<Schemas["SubscriptionDto"]>(context, "/subscription"),
  };
}

test("an account cannot see or change anything of another", async ({ context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const guest = newPerson("Convidada");
  expect((await call(context, "POST", "/invitations", { email: guest.email, role: "broker" })).status).toBe(201);
  await expect.poll(async () => (await auditRecords(context)).length).toBeGreaterThanOrEqual(2);
  const [records, before] = [await auditRecords(context), await snapshot(context)];

  const strangerContext = await newContext();
  await signUpOwner(strangerContext, "Bruno");
  await expect.poll(async () => (await auditRecords(strangerContext)).length).toBeGreaterThanOrEqual(1);

  const attempts: [string, string, unknown?][] = [
    ["GET", `/audit-records/${records[0].id}`],
    ["PATCH", `/members/${before.members[0].id}`, { role: "assistant" }],
    ["DELETE", `/members/${before.members[0].id}`],
    ["DELETE", `/invitations/${before.invitations[0].id}`],
    ["POST", `/invitations/${before.invitations[0].id}/resend`],
    ["DELETE", `/sessions/${before.sessions[0].id}`],
  ];
  for (const [method, path, data] of attempts) {
    expect((await call(strangerContext, method, path, data)).status, `${method} ${path}`).toBe(404);
  }

  const seen = JSON.stringify([await snapshot(strangerContext), await auditRecords(strangerContext)]);
  const ids = [before.me, ...before.members, ...before.invitations, ...before.sessions, ...records].map(({ id }) => id);
  for (const value of [...ids, before.me.workspace?.id, ana.name, ana.account, ana.email, guest.email]) {
    expect(seen).not.toContain(value);
  }
  expect(await snapshot(context)).toEqual(before);
});
