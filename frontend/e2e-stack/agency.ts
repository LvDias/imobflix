import type { BrowserContext } from "@playwright/test";
import { call, get, joinAccount, newPhone, send, signUpAgency, type Person, type Schemas } from "./test";

export type Contact = Schemas["ContactDto"];
export type Failure = Schemas["ErrorBody"];
export type Member = { context: BrowserContext; id: string } & Pick<Person, "name" | "email" | "password">;

export const cpf = (value: string) => ({ document: { type: "cpf", value } });

/** An agency with Ana, who owns it, Davi, who administers it, and the brokers Bruno and Caio. */
export async function team(context: BrowserContext, newContext: () => Promise<BrowserContext>) {
  const owner = await signUpAgency(context, "Ana");
  const people: Omit<Member, "id">[] = [{ ...owner, context }];
  for (const [name, role] of [["Davi", "admin"], ["Bruno", "broker"], ["Caio", "broker"]] as const) {
    const own = await newContext();
    people.push({ ...(await joinAccount(context, own, name, role)), context: own });
  }
  const members = await get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
  const [ana, davi, bruno, caio] = people.map(
    (person): Member => ({ ...person, id: members.find(({ name }) => name === person.name)!.id }),
  );
  return { ana, davi, bruno, caio };
}

export const register = ({ context }: Member, name: string, data: object = {}) =>
  send<Contact>(context, "POST", "/contacts", { name, whatsapp: newPhone(), ownership: "me", ...data });

export const read = ({ context }: Member, id: string) => get<Contact>(context, `/contacts/${id}`);

export async function handOver(member: Member, id: string, to: Member | null) {
  const { version } = await read(member, id);
  return call<Failure>(member.context, "PUT", `/contacts/${id}/assignee`, { version, assignee_id: to?.id ?? null });
}
