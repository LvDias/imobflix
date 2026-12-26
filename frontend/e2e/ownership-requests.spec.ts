import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";
import { openContactRows } from "./record-rows";

test.beforeEach(({ context }) => openContactRows(context));

type Schemas = components["schemas"];

const name = (first: string) => `${first} ${"Sobrenome ".repeat(20)}`.slice(0, 119) + "o";
const caio = { id: "membro-caio", name: name("Caio"), role: "broker" };
const davi = { id: "membro-davi", name: "Davi Teste", role: "broker" };
const ana = { id: "membro-ana", name: "Ana Exemplo", role: "owner" };
const reason = "Combinado na reunião de hoje, com todos presentes. ".repeat(10).slice(0, 500);
const bia: Schemas["ContactDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  version: 3,
  contact_type: "person",
  name: name("Bia"),
  whatsapp: "+5562999990000",
  profiles: ["buyer"],
  labels: [],
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
};
const ofCaio: Schemas["ContactOriginDto"] = {
  ownership: "broker",
  owner_id: caio.id,
  assignee_id: davi.id,
  changed_by_others: [],
};
const request: NonNullable<Schemas["ContactOriginDto"]["open_request"]> = {
  id: "0193e0a0-0000-7000-8000-0000000000a1",
  to: "agency",
  requested_by_id: ana.id,
  reason,
  created_at: "2026-12-23T15:00:00Z",
  can_answer: true,
  can_cancel: false,
};
const row = (over: Partial<Schemas["OwnershipRequestDto"]>): Schemas["OwnershipRequestDto"] => ({
  ...request,
  can_answer: false,
  reason: null,
  contact_id: bia.id,
  contact_name: bia.name,
  broker_id: caio.id,
  status: "open",
  ...over,
});
const rows = [
  row({ id: "1", can_answer: true, reason }),
  row({ id: "2", to: "broker" }),
  row({ id: "3", status: "refused", answered_by_id: ana.id, answered_at: "2026-12-24T15:00:00Z" }),
  row({ id: "4", status: "cancelled", answered_at: "2026-12-24T15:00:00Z", contact_name: null }),
];

type Notice = Schemas["OwnerNoticeDto"];
const notice = (kind: Notice["kind"], at: number, over: Partial<Notice> = {}): Notice => ({
  id: `0193e0a0-0000-7000-8000-0000000001${at + 10}`,
  kind,
  actor_id: ana.id,
  left_deal: false,
  waits_in_departures: false,
  is_seen: at > 1,
  occurred_at: "2026-12-23T17:32:00Z",
  about: { contact_id: bia.id, contact_name: bia.name, is_contact_removed: false, deal: null, fields: [], previous: null },
  ...over,
});
const about = (over: Partial<Schemas["NoticeAboutDto"]>) => ({
  about: { contact_id: bia.id, contact_name: bia.name, is_contact_removed: false, fields: [], ...over },
});
const casa = { deal: { id: "0193e0a0-0000-7000-8000-0000000000d1", property_title: "Casa Inventada" } };
const allNotices = [
  notice(
    "contact_edited",
    0,
    about({
      fields: ["name", "whatsapp", "email", "document", "rg_issuer", "address"],
      previous: { name: name("Beatriz"), whatsapp: "+5562988887777", email: `${"b".repeat(60)}@exemplo.com` },
    }),
  ),
  notice("request_cancelled", 1, { actor_id: null }),
  notice("contact_merged", 2, about({ previous: { name: "Beatriz Antiga" } })),
  notice("contact_assigned", 3, { actor_id: "quem-saiu" }),
  notice("contact_exported", 4),
  notice("deal_edited", 5, { ...about({ ...casa, fields: ["due_on", "assignees"] }), left_deal: true }),
  notice("deal_edited", 6, { about: null, left_deal: true }),
  notice("deal_moved", 7),
  notice("deal_closed", 8, about(casa)),
  notice("deal_lost", 9, about(casa)),
  notice("deal_reopened", 10, about(casa)),
  notice("request_opened", 11),
  notice("request_accepted", 12, { about: null }),
  notice("request_refused", 13),
];

async function serve(page: Page, { reader = caio, origin = ofCaio, notices = [] as Notice[], others = [] as unknown[], hasProperties = false } = {}) {
  const sent: unknown[] = [];
  let seen: string[] = [];
  let contact = { ...bia, origin };
  let lost = false;
  const current = owner.workspace;
  if (!current) throw new Error("the account of the tests is missing");
  const role = reader.role as Schemas["RoleDto"];
  const permissions = role === "owner" ? current.permissions : ["customer:read", "customer:write", "customer:document", ...(hasProperties ? ["property:read"] : [])];
  await page.route("**/api/**", async (route) => {
    const asked = route.request();
    const url = new URL(asked.url());
    const path = url.pathname.replace("/api/", "");
    const reply = (data: unknown) => route.fulfill({ json: { data } });
    const list = (data: unknown[]) =>
      route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } });
    if (path === "me") {
      const workspaces = [{ id: current.id, name: "Imobiliária Exemplo", kind: "agency", role }, ...others];
      return reply({ ...owner, properties_enabled: hasProperties, workspaces, workspace: { ...current, role, permissions } });
    }
    if (path === "members") {
      return list([ana, caio, davi].map((person) => ({ ...person, is_current_user: person === reader })));
    }
    if (path === "ownership-requests") return list(url.searchParams.has("answerable") ? rows.slice(0, 1) : rows);
    if (path === "owner-notices") {
      const now = notices.map((one) => ({ ...one, is_seen: one.is_seen || seen.includes(one.id) }));
      return list(url.searchParams.has("unseen") ? now.filter(({ is_seen }) => !is_seen) : now);
    }
    if (path === "owner-notices/seen") seen = [...seen, ...asked.postDataJSON().ids];
    if (path === "contacts/ownership-reviews") return list(reader === ana ? [{}, {}] : []);
    if (path === `contacts/${bia.id}`) {
      if (!lost) return reply(contact);
      return route.fulfill({ status: 404, json: { error: { code: "not_found", field: null, message: "Não existe" } } });
    }
    if (path === "contacts") return list([bia]);
    if (["contact-documents", "stages", "labels"].includes(path)) return reply([]);
    if (asked.method() === "GET") return list([]);
    sent.push([path.split("/").at(-1), asked.postDataJSON()]);
    if (path.endsWith("/ownership-requests")) {
      contact = { ...contact, origin: { ...origin, open_request: { ...request, can_answer: false, can_cancel: true } } };
      return route.fulfill({ status: 201, json: { data: { id: request.id } } });
    }
    lost = path.endsWith("/accept");
    return route.fulfill({ status: 204 });
  });
  return { sent };
}

const shot = (page: Page, file: string) =>
  process.env.SHOTS ? page.screenshot({ path: `${process.env.SHOTS}/${file}.png` }) : undefined;
const attendance = (page: Page) => page.getByRole("region", { name: "Atendimento" });
const record = `/clientes/${bia.id}#atendimento`;

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test.describe(`${width} px, ${colorScheme}`, () => {
      const at = `${width}-${colorScheme}`;
      const open = async (page: Page, path: string) => {
        await page.setViewportSize({ width, height: 800 });
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        await page.goto(path);
      };

      test("the broker accepts, loses the customer and is told so in the list", async ({ page }) => {
        const { sent } = await serve(page, { origin: { ...ofCaio, open_request: request } });
        await open(page, "/agenda");
        await page.goto(record);
        await expect(page.getByRole("heading", { name: "Atendimento" })).toBeFocused();
        await expect(attendance(page).getByText("Ana Exemplo pediu em 23/12/2026.")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `pedido-${at}`);
        await attendance(page).getByRole("button", { name: "Aceitar" }).click();
        const dialog = page.getByRole("alertdialog", { name: "Passar o cliente para a imobiliária?" });
        await expect(dialog.getByText("Você deixa de ver este cliente na hora.")).toBeVisible();
        await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
        await expectAccessible(page, width);
        await shot(page, `aceitar-${at}`);
        await dialog.getByRole("button", { name: "Aceitar pedido" }).click();
        await expect(page).toHaveURL(/\/clientes$/);
        await expect(page.getByText(/você não vê mais o cadastro\./)).toBeVisible();
        await expect(page.getByText("Não encontramos este cliente")).toHaveCount(0);
        expect(sent).toEqual([["accept", { version: 3 }]]);
        await shot(page, `perdeu-${at}`);
        await page.goBack();
        await expect(page).toHaveURL(/\/agenda$/);
        await expect(page.getByText(/^Bia /)).toHaveCount(0);
      });

      test("the broker who loses the customer is told that what was typed on a page left behind went too", async ({ page }) => {
        await serve(page, { origin: { ...ofCaio, open_request: request } });
        await open(page, "/clientes?novo=1");
        await page.getByRole("dialog", { name: "Novo cliente" }).getByLabel("Nome").fill("Leo Inventado");
        await page.evaluate((url) => (window as unknown as { next: { router: { push: (url: string) => void } } }).next.router.push(url), record);
        await attendance(page).getByRole("button", { name: "Aceitar" }).click();
        await page.getByRole("alertdialog").getByRole("button", { name: "Aceitar pedido" }).click();
        await expect(page).toHaveURL(/\/clientes$/);
        await expect(page.getByText(/você não vê mais o cadastro\. O que você digitou não foi salvo\.$/)).toBeVisible();
      });

      test("the owner asks with a reason and then waits", async ({ page }) => {
        const { sent } = await serve(page, { reader: ana });
        await open(page, record);
        await attendance(page).getByRole("button", { name: "Pedir mudança" }).click();
        const sheet = page.getByRole("dialog", { name: "Mudar quem trouxe" });
        await sheet.getByRole("textbox").fill("Combinado");
        await expectAccessible(page, width);
        await shot(page, `pedir-${at}`);
        await sheet.getByRole("button", { name: "Enviar pedido" }).click();
        await expect(page.getByRole("heading", { name: /^Pedido para passar/ })).toBeFocused();
        await expect(attendance(page).getByRole("button", { name: "Cancelar pedido" })).toBeVisible();
        expect(sent).toEqual([["ownership-requests", { reason: "Combinado" }]]);
        await expectAccessible(page, width);
        await shot(page, `espera-${at}`);
      });

      test("Início, Clientes and the list lead to what waits for an answer", async ({ page }) => {
        await serve(page);
        await open(page, "/");
        const block = page.getByRole("region", { name: "Pedidos para responder (1)" });
        await expect(block.getByRole("link", { name: bia.name.trim() })).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `inicio-${at}`);
        await page.goto("/clientes");
        await page.getByRole("link", { name: "Pedidos sobre quem trouxe, 1 para responder" }).click();
        await expect(page.getByRole("heading", { name: "Pedidos sobre quem trouxe" })).toBeVisible();
        await expect(page.getByText("Esperando a sua resposta")).toBeVisible();
        await expect(page.getByText("Cancelado pelo sistema em 24/12/2026")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `lista-${at}`);
        await page.getByRole("link", { name: /^Responder ao pedido/ }).click();
        await expect(attendance(page)).toBeVisible();
      });
    });
  }
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}-${colorScheme}`;
    test(`the notices are led to, read and marked at ${width} px, ${colorScheme}`, async ({ page }) => {
      const { sent } = await serve(page, { notices: allNotices });
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/");
      const block = page.getByRole("region", { name: "Avisos novos (2)" });
      await expect(block).toBeVisible();
      await expect(page.getByRole("region", { name: "Pedidos para responder (1)" })).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `inicio-avisos-${at}`);
      await page.goto("/clientes");
      const button = page.getByRole("link", { name: "Avisos sobre os seus clientes, 2 novos" });
      await expect(button).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `clientes-${at}`);
      expect(sent).toEqual([]);
      await button.click();
      await expect(page.getByRole("heading", { level: 1, name: "Avisos sobre os seus clientes" })).toBeVisible();
      await expect(page.getByRole("link", { name: "Avisos", exact: true })).toHaveAttribute("aria-current", "page");
      await expect(page.getByText("Novo", { exact: true })).toHaveCount(2);
      await expect(page.getByText("Pessoa que saiu da conta · 23/12/2026 14:32")).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `avisos-${at}`);
      if (process.env.SHOTS) {
        await page.screenshot({ path: `${process.env.SHOTS}/avisos-inteira-${at}.png`, fullPage: true });
      }
      expect(sent).toEqual([["seen", { ids: allNotices.slice(0, 2).map(({ id }) => id) }]]);
      await page.getByRole("link", { name: "Pedidos (1)" }).click();
      await expect(page.getByRole("heading", { level: 1, name: "Pedidos sobre quem trouxe" })).toBeVisible();
      await page.getByRole("link", { name: "Avisos", exact: true }).click();
      await expect(page.getByText("Outro cadastro unido a este")).toBeVisible();
      await expect(page.getByText("Novo", { exact: true })).toHaveCount(0);
      expect(sent).toHaveLength(1);
    });
  }

  test(`an admin has the three ways in, and no notice yet, at ${width} px`, async ({ page }) => {
    await serve(page, { reader: ana });
    await page.setViewportSize({ width, height: 800 });
    await page.goto("/clientes");
    await expect(page.getByRole("link", { name: "Revisar quem trouxe (2)" })).toBeVisible();
    await shot(page, `clientes-titular-${width}`);
    await page.getByRole("link", { name: "Avisos sobre os seus clientes", exact: true }).click();
    await expect(page.getByText("Nenhum aviso ainda")).toBeVisible();
    await expectAccessible(page, width);
    await shot(page, `avisos-vazia-${width}`);
  });
}

test("the link of the e-mail marks nothing until the person stays in the open account", async ({ page }) => {
  const other = { id: "0193e0a0-0000-7000-8000-0000000000b2", name: "Outra Imobiliária", kind: "agency", role: "broker" };
  const { sent } = await serve(page, { notices: allNotices, others: [other] });
  await page.goto(`/clientes/avisos?conta=${other.id}`);
  const question = page.getByRole("alertdialog", { name: "Abrir a conta Outra Imobiliária?" });
  await expect(question).toBeVisible();
  await expect(page.getByText("Outro cadastro unido a este")).toBeVisible();
  await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
  await page.waitForTimeout(500);
  expect(sent).toEqual([]);
  await question.getByRole("button", { name: "Ficar na conta atual" }).click();
  await expect(page).toHaveURL(/\/clientes\/avisos$/);
  await expect.poll(() => sent).toEqual([["seen", { ids: allNotices.slice(0, 2).map(({ id }) => id) }]]);
});

test("the notices and the header of Clientes fit in 320 px", async ({ page }) => {
  await serve(page, { notices: allNotices });
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto("/clientes");
  await expect(page.getByRole("link", { name: /^Avisos sobre os seus clientes/ })).toBeVisible();
  await expectAccessible(page, 320);
  await page.goto("/clientes/avisos");
  await expect(page.getByText("Outro cadastro unido a este")).toBeVisible();
  await expectAccessible(page, 320);
});

const house: NonNullable<Notice["property"]> = {
  property_id: "0193e0a0-0000-7000-8000-0000000000e1",
  code: "IM-0042",
  title: `Casa ${"Inventadacomumnomelongo ".repeat(6)}`.slice(0, 120).trim(),
  is_property_removed: false,
  sections: ["data", "price", "photos", "rental"],
};
const ofProperties = [
  notice("property_edited", 0, { about: null, property: house }),
  notice("property_edited", 1, { about: null, property: null }),
  notice("contact_exported", 2),
  notice("property_status_changed", 3, { about: null, property: { ...house, sections: [] } }),
  notice("property_edited", 4, { about: null, property: { ...house, code: "IM-0017", is_property_removed: true, sections: ["price"] } }),
];

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the captor reads what others changed in their properties, at ${width} px, ${colorScheme}`, async ({ page }) => {
      const { sent } = await serve(page, { notices: ofProperties, hasProperties: true });
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/");
      const block = page.getByRole("region", { name: "Avisos novos (2)" });
      await expect(block.getByRole("link", { name: "Ver avisos" })).toBeVisible();
      await expect(block.getByRole("listitem")).toHaveCount(0);
      await expectAccessible(page, width);
      await page.goto("/clientes");
      await page.getByRole("link", { name: "Avisos, 2 novos" }).click();
      await expect(page.getByRole("heading", { level: 1, name: "Avisos", exact: true })).toBeVisible();
      const list = page.getByRole("listitem");
      await expect(list.filter({ hasText: "Situação do imóvel alterada" }).getByRole("link", { name: /^IM-0042 · Casa/ })).toHaveAttribute("href", `/imoveis/${house.property_id}`);
      await expect(list.filter({ hasText: "Imóvel que não está mais disponível para você" }).getByRole("link")).toHaveCount(0);
      await expect(list.filter({ hasText: "IM-0017" }).getByRole("link")).toHaveCount(0);
      await expectAccessible(page, width);
      await expect.poll(() => sent).toEqual([["seen", { ids: ofProperties.slice(0, 2).map(({ id }) => id) }]]);
    });
  }
}

test("a refusal that comes while the question is still leaving takes the focus", async ({ page }) => {
  await serve(page, { origin: { ...ofCaio, open_request: request } });
  const message = "Este pedido não pode ser recusado agora.";
  await page.route("**/api/ownership-requests/*/refuse", (route) =>
    route.fulfill({ status: 409, json: { error: { code: "refused", field: null, message } } }),
  );
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.goto(record);
  await attendance(page).getByRole("button", { name: "Recusar" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Recusar pedido" }).click();
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
  const alert = attendance(page).getByRole("alert");
  await expect(alert).toHaveText(message);
  await expect(alert.locator("xpath=ancestor::*[@tabindex='-1'][1]")).toBeFocused();
});

test("every button of the two questions can be reached at 320x256", async ({ page }) => {
  await serve(page, { origin: { ...ofCaio, open_request: request } });
  await page.setViewportSize({ width: 320, height: 256 });
  await page.goto(record);
  await attendance(page).getByRole("button", { name: "Aceitar" }).click();
  const dialog = page.getByRole("alertdialog");
  for (const label of ["Aceitar pedido", "Cancelar"]) {
    const button = dialog.getByRole("button", { name: label });
    await button.scrollIntoViewIfNeeded();
    await expect(button).toBeInViewport({ ratio: 1 });
  }
  await dialog.getByRole("button", { name: "Cancelar" }).click();
  await expect(attendance(page).getByRole("button", { name: "Aceitar" })).toBeFocused();
  await expectAccessible(page, 320);
});
