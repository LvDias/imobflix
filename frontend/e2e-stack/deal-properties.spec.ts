import { randomUUID } from "node:crypto";
import type { BrowserContext } from "@playwright/test";
import { newCpf } from "./stack";
import { address, call, expect, get, newPhone, send, signUpOwner, test, type Schemas } from "./test";

type Contact = Schemas["ContactDto"];
type Deal = Schemas["DealDto"];
type Property = Schemas["PropertyDto"];

const place = { state: "GO", city: "Goiânia", district: "Setor Bueno" };
const today = () => new Intl.DateTimeFormat("sv-SE", { timeZone: "America/Sao_Paulo" }).format(new Date());

const register = (context: BrowserContext, name: string, data: object = {}) =>
  send<Contact>(context, "POST", "/contacts", { name, whatsapp: newPhone(), ...data });

/** Sends the properties that the preview shows without another owner, as the screen does. */
async function anonymize(context: BrowserContext, { id, name }: Contact) {
  const { properties } = await get<Schemas["AnonymizationPreviewDto"]>(context, `/contacts/${id}/anonymize`);
  const erased_property_ids = properties.filter((one) => !one.has_other_owners).map((one) => one.id);
  return call(context, "POST", `/contacts/${id}/anonymize`, { name, erased_property_ids });
}

async function setOwner(context: BrowserContext, propertyId: string, owner: Contact) {
  const { version } = await get<Property>(context, `/properties/${propertyId}`);
  await send(context, "PUT", `/properties/${propertyId}/owners`, { version, contact_ids: [owner.id] });
}

async function flatOf(context: BrowserContext, owner: Contact) {
  const flat = { action_id: randomUUID(), purpose: "sale", category: "apartment", ...place };
  const { id } = await send<Property>(context, "POST", "/properties", flat);
  await setOwner(context, id, owner);
  return id;
}

/** An open deal, linked to the property only afterwards, as on the screen of the deal. */
async function linkedDeal(context: BrowserContext, buyer: Contact, propertyId: string) {
  const { id } = await send<Schemas["SavedDealDto"]>(context, "POST", "/deals", { contact_id: buyer.id, intent: "buy" });
  const { version, linked_property } = await get<Deal>(context, `/deals/${id}`);
  expect(linked_property ?? null).toBeNull();
  await send(context, "PATCH", `/deals/${id}`, { version, property_id: propertyId });
  const deal = await get<Deal>(context, `/deals/${id}`);
  expect(deal.linked_property).toMatchObject({ id: propertyId, is_removed: false, lacks_owner_in_deal: true });
  return deal;
}

test("closing a deal keeps who owned its property that day, and nobody else", async ({ context }) => {
  await signUpOwner(context, "Ana");
  const buyer = await register(context, "Bia Inventada", { document: { type: "cpf", value: newCpf() }, rg: "1234567", ...address });
  const owner = await register(context, "Rui Inventado");
  const flat = await flatOf(context, owner);

  await test.step("the deal is linked to the property and closed", async () => {
    const { id, version } = await linkedDeal(context, buyer, flat);
    await send(context, "POST", `/deals/${id}/close`, {
      version,
      property_title: "Apartamento Inventado",
      sale_value_cents: 30_000_000,
      fee: { amount_cents: 900_000 },
      closed_on: today(),
    });
    expect((await get<Deal>(context, `/deals/${id}`)).linked_property?.id).toBe(flat);
  });

  await test.step("who sold it is kept, also after the property has another owner, who is not", async () => {
    const kept = { status: 409, body: { error: { code: "retention_period", closed_on: today(), as_owner: true } } };
    expect(await anonymize(context, owner)).toMatchObject(kept);
    const next = await register(context, "Caio Inventado");
    await setOwner(context, flat, next);
    expect(await anonymize(context, owner)).toMatchObject(kept);
    expect((await get<Contact>(context, `/contacts/${owner.id}`)).name).toBe(owner.name);
    expect((await anonymize(context, next)).status).toBe(204);
  });

  await test.step("a lost deal keeps nobody", async () => {
    const other = await register(context, "Davi Inventado");
    const { id, version } = await linkedDeal(context, buyer, await flatOf(context, other));
    await send(context, "POST", `/deals/${id}/lose`, { version, reason: "no_answer" });
    expect((await anonymize(context, other)).status).toBe(204);
  });
});

test("the properties of an owner do not exist for another account", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const owner = await register(context, "Rui Inventado");
  const flat = await flatOf(context, owner);
  const path = `/properties/of-owner/${owner.id}`;
  expect((await get<{ id: string }[]>(context, path)).map(({ id }) => id)).toEqual([flat]);

  const stranger = await newContext();
  await signUpOwner(stranger, "Caio");
  const own = await register(stranger, "Davi Inventado");
  expect(await get(stranger, `/properties/of-owner/${own.id}`)).toEqual([]);
  expect(await call(stranger, "GET", path)).toMatchObject({ status: 404, body: { error: { code: "not_found" } } });
});
