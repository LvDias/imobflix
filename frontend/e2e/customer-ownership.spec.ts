import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";
import { openContactRows } from "./record-rows";

test.beforeEach(({ context }) => openContactRows(context));

type Schemas = components["schemas"];

const [ana, caio, davi] = [
  { id: "membro-ana", name: "Ana Exemplo", role: "owner", is_current_user: true },
  { id: "membro-caio", name: "Caio Teste de Sobrenome Bastante Comprido Para Caber", role: "broker", is_current_user: false },
  { id: "membro-davi", name: "Davi Teste", role: "broker", is_current_user: false },
] as const;
const bia: Schemas["ContactDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  version: 3,
  contact_type: "person",
  name: "Bia Inventada de Sobrenome Bastante Comprido Para Caber",
  whatsapp: "+5562999990000",
  email: "bia@exemplo.com",
  document: { type: "cpf", ending: "25" },
  birth_date: "1985-03-12",
  profession: "Arquiteta",
  profiles: ["buyer"],
  labels: [],
  source: "ad",
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
  notes: null,
};
const agency: Schemas["ContactOriginDto"] = {
  ownership: "agency",
  owner_id: null,
  assignee_id: caio.id,
  changed_by_others: [],
};
const beatriz: Schemas["ContactDto"] = {
  ...bia,
  id: "0193e0a0-0000-7000-8000-0000000000b2",
  name: "Beatriz Inventada",
  origin: { ...agency, ownership: "broker", owner_id: davi.id, assignee_id: davi.id },
};
const reviews: Schemas["OwnershipReviewDto"][] = [bia, beatriz].map(({ id, name }, index) => ({
  contact_id: id,
  name,
  owner_id: index ? davi.id : caio.id,
  registered_at: "2026-12-20T15:00:00Z",
  is_repeated: index === 0,
  older_contact_id: index ? null : beatriz.id,
}));

async function serve(page: Page, { role = "owner" as Schemas["RoleDto"], origin = agency } = {}) {
  const sent: unknown[] = [];
  let contact = { ...bia, origin };
  let waiting = reviews;
  const current = owner.workspace;
  if (!current) throw new Error("the account of the tests is missing");
  const permissions =
    role === "owner" ? current.permissions : ["customer:read", "customer:write", "customer:document", "deal:close"];
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace("/api/", "");
    const reply = (data: unknown) => route.fulfill({ json: { data } });
    const list = (data: unknown[]) =>
      route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } });
    if (path === "me") {
      const workspaces = [{ id: current.id, name: "Imobiliária Exemplo", kind: "agency", role }];
      return reply({ ...owner, workspaces, workspace: { ...current, role, permissions } });
    }
    if (path === "members") return list([ana, caio, davi]);
    if (path === "contacts/ownership-reviews") return list(waiting);
    if (path === "contacts") return list([bia, beatriz]);
    if (path === `contacts/${bia.id}`) return reply(contact);
    if (path === `contacts/${beatriz.id}`) return reply(beatriz);
    if (path === "contact-documents" || path === "stages" || path === "labels") return reply([]);
    if (path.endsWith("/merge-comparison")) return reply({ different: [] });
    if (path.endsWith("/exports")) {
      const error = { code: "rate_limited", field: null, message: "Limite" };
      return route.fulfill({ status: 429, headers: { "Retry-After": "14500" }, json: { error } });
    }
    if (request.method() === "GET") return list([]);
    sent.push([path.split("/").at(-1), request.postDataJSON()]);
    if (path.endsWith("/assignee")) {
      contact = { ...contact, version: 4, origin: { ...origin, assignee_id: request.postDataJSON().assignee_id } };
    }
    if (path.endsWith("/restore-data")) {
      contact = { ...contact, version: 4, origin: { ...origin, changed_by_others: [] } };
    }
    if (path.endsWith("/ownership-review")) {
      waiting = waiting.filter(({ contact_id }) => !path.includes(contact_id));
      return route.fulfill({ status: 204 });
    }
    return reply({ id: bia.id, version: 4 });
  });
  return { sent };
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test.describe(`${width} px, ${colorScheme}`, () => {
      const open = async (page: Page, path: string) => {
        await page.setViewportSize({ width, height: 800 });
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        await page.goto(path);
      };

      test("owner sees the repeated customer and changes the person in charge", async ({ page }) => {
        const repeated = [
          { id: "outra", name: "Bianca Inventada", owner_id: null, assignee_id: null },
          { id: beatriz.id, name: beatriz.name, owner_id: davi.id, assignee_id: davi.id },
        ];
        const { sent } = await serve(page, { origin: { ...agency, repeated } });
        await open(page, `/clientes/${bia.id}`);
        await expect(page.getByText("Quem trouxe: Davi Teste")).toBeVisible();
        await expect(page.getByRole("region", { name: "Atendimento" }).getByText(caio.name)).toBeVisible();
        await expectAccessible(page, width);
        await page.getByRole("button", { name: "Trocar responsável" }).click();
        const sheet = page.getByRole("dialog", { name: "Trocar responsável" });
        await sheet.getByRole("radio", { name: davi.name }).click();
        await expect(sheet.getByText("Davi Teste passa a ver o cadastro.")).toBeVisible();
        await expectAccessible(page, width);
        await sheet.getByRole("button", { name: "Salvar" }).click();
        await expect(page.getByText("Responsável alterado.")).toBeVisible();
        await expect(page.getByRole("button", { name: "Trocar responsável" })).toBeFocused();
        expect(sent).toEqual([["assignee", { version: 3, assignee_id: davi.id }]]);
      });

      test("who brought the customer goes back to their value", async ({ page }) => {
        const changed_at = "2026-12-20T15:00:00Z";
        const { sent } = await serve(page, {
          role: "broker",
          origin: {
            ownership: "broker",
            owner_id: ana.id,
            assignee_id: ana.id,
            changed_by_others: [
              { block: "document", changed_at },
              { block: "birth_date", changed_at },
              { block: "profession", changed_at },
            ],
          },
        });
        await open(page, `/clientes/${bia.id}`);
        await expect(page.getByText(/^Outra pessoa alterou o CPF em 20\/12\/2026/)).toBeVisible();
        await expect(page.getByRole("button", { name: "Unir com outro cadastro" })).toBeVisible();
        await expect(page.getByRole("button", { name: "Exportar dados" })).toHaveCount(0);
        await expectAccessible(page, width);
        await page.getByRole("button", { name: "Voltar ao meu valor: a profissão" }).click();
        const dialog = page.getByRole("alertdialog");
        await expectAccessible(page, width);
        await dialog.getByRole("button", { name: "Voltar ao meu valor" }).click();
        await expect(page.getByText("Seu valor voltou.")).toBeVisible();
        await expect(page.getByRole("heading", { name: "Sobre a pessoa" })).toBeFocused();
        expect(sent).toEqual([["restore-data", { version: 3, block: "profession" }]]);
      });

      test("owner reviews who brought", async ({ page }) => {
        const { sent } = await serve(page);
        await open(page, "/clientes");
        await expect(page.getByRole("link", { name: "Revisar quem trouxe (2)" })).toBeVisible();
        await expectAccessible(page, width);
        await page.getByRole("link", { name: "Revisar quem trouxe (2)" }).click();
        await expect(page.getByText("Parece repetido")).toBeVisible();
        await expect(page.getByText(davi.name)).toBeVisible();
        await expectAccessible(page, width);
        for (const { name } of reviews) await page.getByRole("button", { name: `Marcar como revisado: ${name}` }).click();
        await expect(page.getByText("Nada para revisar")).toBeVisible();
        await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
        expect(sent).toHaveLength(2);
      });

      test("asks who brought a new customer, and refuses the merge of two origins", async ({ page }) => {
        await serve(page);
        await open(page, "/clientes?novo=1");
        const form = page.getByRole("dialog", { name: "Novo cliente" });
        await form.getByLabel("Nome").fill("Dora Nova");
        await form.getByLabel("WhatsApp").fill("62999990001");
        await form.getByRole("button", { name: "Salvar" }).click();
        await expect(form.getByText("Diga quem trouxe este cliente.")).toBeVisible();
        await expect(form.getByRole("radio", { name: "Eu trouxe" })).toBeFocused();
        await expectAccessible(page, width);

        await open(page, `/clientes/${bia.id}`);
        await page.getByRole("button", { name: "Unir com outro cadastro" }).click();
        const merge = page.getByRole("dialog", { name: "Unir cadastros" });
        await merge.getByRole("searchbox").fill("Beatriz");
        await merge.getByRole("button", { name: /Beatriz Inventada/ }).click();
        await expect(merge.getByText("Beatriz Inventada: trazido por Davi Teste.")).toBeVisible();
        await expectAccessible(page, width);
      });

      test("says the two limits of the export", async ({ page }) => {
        await serve(page);
        await open(page, `/clientes/${bia.id}`);
        await page.getByRole("button", { name: "Exportar dados" }).click();
        await page.getByRole("button", { name: "Baixar arquivo" }).click();
        await expect(page.getByText(/de 10 por hora e 50 por dia\. Tente de novo em 5 horas\./)).toBeVisible();
        await expectAccessible(page, width);
      });
    });
  }
}

test("keeps the focused person visible at 320x256, with the longest name", async ({ page }) => {
  await serve(page);
  await page.setViewportSize({ width: 320, height: 256 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(`/clientes/${bia.id}`);
  await page.getByRole("button", { name: "Trocar responsável" }).click();
  const sheet = page.getByRole("dialog", { name: "Trocar responsável" });
  await sheet.getByRole("radio", { name: caio.name }).focus();
  for (const name of [davi.name, "Sem responsável"]) {
    await page.keyboard.press("ArrowDown");
    const radio = sheet.getByRole("radio", { name });
    await expect(radio).toBeFocused();
    const isVisible = () =>
      radio.evaluate((node) => {
        const { left, top, width, height } = node.getBoundingClientRect();
        return node.contains(document.elementFromPoint(left + width / 2, top + height / 2));
      });
    // Safari scrolls to the focused field on the next frame.
    await expect.poll(isVisible).toBe(true);
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
});
