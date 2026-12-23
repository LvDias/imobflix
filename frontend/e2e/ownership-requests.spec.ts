import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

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

async function serve(page: Page, { reader = caio, origin = ofCaio } = {}) {
  const sent: unknown[] = [];
  let contact = { ...bia, origin };
  let lost = false;
  const current = owner.workspace;
  if (!current) throw new Error("the account of the tests is missing");
  const role = reader.role as Schemas["RoleDto"];
  const permissions = role === "owner" ? current.permissions : ["customer:read", "customer:write", "customer:document"];
  await page.route("**/api/**", async (route) => {
    const asked = route.request();
    const url = new URL(asked.url());
    const path = url.pathname.replace("/api/", "");
    const reply = (data: unknown) => route.fulfill({ json: { data } });
    const list = (data: unknown[]) =>
      route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } });
    if (path === "me") {
      const workspaces = [{ id: current.id, name: "Imobiliária Exemplo", kind: "agency", role }];
      return reply({ ...owner, workspaces, workspace: { ...current, role, permissions } });
    }
    if (path === "members") {
      return list([ana, caio, davi].map((person) => ({ ...person, is_current_user: person === reader })));
    }
    if (path === "ownership-requests") return list(url.searchParams.has("answerable") ? rows.slice(0, 1) : rows);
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
