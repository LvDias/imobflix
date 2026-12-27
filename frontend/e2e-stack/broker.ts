import { randomUUID } from "node:crypto";
import type { BrowserContext } from "@playwright/test";
import { webUrl } from "./stack";
import { expect, get, newPhone, send, shownAccount, type Schemas } from "./test";

type Property = Schemas["PropertyDto"];
type Photo = Schemas["PropertyPhotoDto"];

/** A complete profile, which a site and the catalogue need. */
export async function fillProfile(context: BrowserContext, cpf: string, photo: Buffer, { name, creci } = { name: "Ana", creci: "12345" }) {
  const save = (step: string, data: object) => send(context, "PUT", `/profile/${step}`, { version: 0, ...data });
  await save("identification", {
    full_name: `${name} Inventada`,
    professional_name: `${name} Exemplo`,
    document: { type: "cpf", value: cpf },
  });
  await save("creci", { number: creci, state: "GO", type: "individual", status: "active" });
  await save("contact", {
    zip_code: "74000000", street: "Rua Reservada", number: "10", district: "Centro", city: "Goiânia", state: "GO", phones: [], social_links: [],
  });
  await save("service-area", { cities: ["Goiânia"], neighborhoods: [], specialties: [] });
  const sent = await context.request.put(`${webUrl}/api/profile/photo`, {
    data: photo,
    headers: { "Content-Type": "application/octet-stream", Origin: webUrl, ...(await shownAccount(context)) },
  });
  expect(sent.status(), await sent.text()).toBe(200);
}

/** A house with a photo and a signed authorization in force: what a site and the catalogue may show. */
export async function registerAuthorized(context: BrowserContext, photo: Buffer) {
  const owner = await send<Schemas["ContactDto"]>(context, "POST", "/contacts", { name: "Olga Reservada", whatsapp: newPhone() });
  const { id, version } = await send<Property>(context, "POST", "/properties", {
    action_id: randomUUID(), purpose: "sale", category: "house", state: "GO", city: "Goiânia", district: "Setor Inventado",
    street: "Rua Escondida", number: "77", sale_price_cents: 45_000_000, private_notes: "Nota Reservada",
  });
  await send(context, "PUT", `/properties/${id}/owners`, { version, contact_ids: [owner.id] });
  await send(context, "POST", `/properties/${id}/photos?action_id=${randomUUID()}&batch_id=${randomUUID()}&place=1`, photo);
  const photos = () => get<Photo[]>(context, `/properties/${id}/photos`);
  await expect.poll(async () => (await photos())[0]?.status, { timeout: 60_000 }).toBe("ready");
  const terms = {
    purpose: "sale", signer_ids: [owner.id], given_to: "Ana Exemplo", is_exclusive: false, starts_on: "2026-01-02", has_no_end: true,
  };
  const signed = { name: "autorizacao.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.7 autorizacao inventada") };
  const registered = await context.request.post(`${webUrl}/api/properties/${id}/authorizations?action_id=${randomUUID()}`, {
    headers: { Origin: webUrl, ...(await shownAccount(context)) },
    multipart: { terms: JSON.stringify(terms), file: signed },
  });
  expect(registered.status(), await registered.text()).toBeLessThan(300);
  return { id, photoId: (await photos())[0].id };
}
