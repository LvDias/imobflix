import { storeAgencyProperty } from "./stack";
import { call, expect, get, heading, newPhone, send, signUpAgency, test, type Schemas } from "./test";

// The site has them off. `make e2e-stack-run E2E_DEPARTURES=false` runs only the files that end in `-off`.
test("with its key off an agency has no properties, not even one that is stored", async ({ page, context }) => {
  await signUpAgency(context, "Ana");
  const { workspace, properties_enabled, can_register_properties } = await get<Schemas["CurrentUserDto"]>(context, "/me");
  expect([properties_enabled, can_register_properties]).toEqual([false, false]);
  const [{ id: captor }] = await get<Schemas["MemberDto"][]>(context, "/members");
  const { id: owner } = await send<Schemas["ContactDto"]>(context, "POST", "/contacts", {
    name: "Olga Inventada", whatsapp: newPhone(), ownership: "me",
  });
  const id = storeAgencyProperty(workspace!.id, 1, {
    belongs_to: "agency", captor, owner, title: "Casa guardada", street: "Rua Inventada", notes: "Nada",
  });
  const own = `/properties/${id}`;
  for (const path of ["/properties", "/properties/places", "/properties/removed", `/properties/of-owner/${owner}`, own, `${own}/overview`, `${own}/owners`, `${own}/history`, `${own}/referral`, `/properties/referred-by/${owner}`]) {
    const { status, body } = await call<Schemas["ErrorBody"]>(context, "GET", path);
    expect([status, body.error.code], path).toEqual([404, "not_found"]);
  }
  await page.goto(`/imoveis/${id}`);
  await expect(heading(page, "Página não encontrada")).toBeVisible();
  await expect(page.getByRole("link", { name: "Imóveis", exact: true })).toHaveCount(0);
});
