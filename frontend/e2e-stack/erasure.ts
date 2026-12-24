import { register, type Failure, type Member } from "./agency";
import { endAttachTermToday, serviceLogs, startRoutines, webUrl } from "./stack";
import { call, expect, get, shownAccount, type Schemas } from "./test";

export type Erasure = Schemas["ErasureDto"];
type Asked = Schemas["RequestErasureResponseDto"] & Partial<Failure>;
type Fields = Record<string, string | { name: string; mimeType: string; buffer: Buffer }>;

export const writtenRequest = { name: "pedido.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.7 pedido inventado") };

async function sendForm<Body>({ context }: Member, path: string, multipart: Fields) {
  const headers = { Origin: webUrl, ...(await shownAccount(context)) };
  const response = await context.request.post(`${webUrl}/api${path}`, { headers, multipart });
  const text = await response.text();
  return { status: response.status(), body: (text ? JSON.parse(text) : undefined) as Body };
}

/** Without `block` or `document_id`, the whole customer. */
export const tryToAsk = (member: Member, contactId: string, fields: Fields = {}) =>
  sendForm<Asked>(member, `/contacts/${contactId}/erasure-requests`, {
    reason: "A pessoa pediu por escrito",
    current_password: member.password,
    ...fields,
  });

export async function ask(...request: Parameters<typeof tryToAsk>) {
  const { status, body } = await tryToAsk(...request);
  expect(status, JSON.stringify(body)).toBe(201);
  return body.data.id!;
}

export const attach = (member: Member, id: string, fields: Fields = { file: writtenRequest }) =>
  sendForm<Failure>(member, `/erasure-requests/${id}/attachment`, fields);

export const contest = ({ context }: Member, id: string, is_attached = false) =>
  call<Failure>(context, "POST", `/erasure-requests/${id}/contest`, { reason: "Ela ainda quer comprar", is_attached });

export const cancel = ({ context }: Member, id: string) => call<Failure>(context, "POST", `/erasure-requests/${id}/cancel`);

export const erasuresOf = ({ context }: Member) => get<Erasure[]>(context, "/erasure-requests?per_page=100");

export async function erasure(member: Member, id: string) {
  const found = (await erasuresOf(member)).find((request) => request.id === id);
  if (!found) throw new Error(`${member.name} does not see the request ${id}`);
  return found;
}

export const noticesOf = ({ context }: Member) => get<Schemas["OwnerNoticeDto"][]>(context, "/owner-notices?per_page=100");

/**
 * What the API does every hour, to the end. The routine takes whole customers before items, and each by `contest_until`.
 * The one made here is an item with the latest: when Davi is warned about it, the routine is done with every other that
 * was due, and none may have failed, because a failed one is only logged.
 */
export async function runRoutines({ davi, caio }: { davi: Member; caio: Member }) {
  const { id: last } = await register(caio, "Última da fila", { rg: "7654321" });
  const request = await ask(davi, last, { block: "rg" });
  expect((await contest(caio, request)).status).toBe(204);
  endAttachTermToday(request);
  startRoutines();
  const isWarned = async () =>
    (await noticesOf(davi)).some(({ kind, about }) => kind === "erasure_term_ending" && about?.contact_id === last);
  await expect.poll(isWarned, { message: "the routine ran to the end", timeout: 60_000 }).toBe(true);
  expect(serviceLogs("api-routines")).not.toMatch(/erasure requests? (was|were) not applied/);
}
