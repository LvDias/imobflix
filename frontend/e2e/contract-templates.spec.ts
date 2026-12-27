import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { allowClipboard } from "./clipboard";
import { expectNothingLost, largeText } from "./large-text";
import { openRecordRows } from "./record-rows";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];

const id = (end: string) => `0193e0a0-0000-7000-8000-0000000000${end}`;
const at = "2026-12-20T15:00:00Z";
const longName = "Bia Inventada de Sobrenome Bastante Comprido Para Caber";
const template: Schemas["ContractTemplateDto"] = {
  id: id("e1"),
  version: 1,
  name: "Compra e venda de imóvel com um nome bem comprido",
  kind: "contract",
  text: `Comprador: {comprador}, CPF {cpf_comprador}, RG {rg_comprador}.\nVendedor: {vendedor}.\n${"Cláusula inventada para o teste.\n\n".repeat(120)}Fim do texto.`,
};
const deal: Schemas["DealDto"] = {
  id: id("d1"),
  version: 1,
  stage_id: "visita",
  property_title: "Apartamento inventado",
  value_cents: 63_000_000,
  fee: { typed: "amount_cents", amount_cents: 910_000, percentage: "1.4000" },
  assignees: [{ id: "ana", name: "Ana Exemplo" }],
  labels: [],
  is_link_unavailable: false,
  leads: [],
  erasure_request_ids: [],
  missing: { deal: [], contacts: [] },
  parties: [{ contact_id: id("b1"), name: longName, role: "buyer", is_main: true, whatsapp: "+5562999990000" }],
  is_late: false,
  possible_duplicate: false,
  created_at: at,
  updated_at: at,
};
const contact: Schemas["ContactDto"] = {
  id: id("b1"),
  version: 1,
  contact_type: "person",
  name: longName,
  whatsapp: "+5562999990000",
  document: { type: "cpf", ending: "25" },
  rg: { ending: "67" },
  profiles: ["buyer"],
  labels: [],
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
};

async function serve(page: Page, { empty = false } = {}) {
  const user = {
    ...owner,
    contract_templates_enabled: true,
    workspace: { ...owner.workspace, permissions: ["customer:read", "customer:write", "customer:document", "customer:manage"] },
  };
  await page.route("**/api/**", (route) => {
    const path = new URL(route.request().url()).pathname.replace("/api/", "");
    const reply = (data: unknown) => route.fulfill({ json: { data } });
    if (path === "me") return reply(user);
    if (path === "contract-templates") return reply(empty ? [] : [{ id: template.id, name: template.name, kind: template.kind }]);
    if (path === `contract-templates/${template.id}`) return reply(template);
    if (path === `deals/${deal.id}`) return reply(deal);
    if (path === `contacts/${contact.id}`) return reply(contact);
    if (path === `contacts/${contact.id}/reveals`) return reply({ value: "52998224725" });
    if (path === "profile") return reply({ missing_publishing_items: [] });
    if (path === "stages") return reply([{ id: "visita", name: "Visita", kind: "open" }]);
    return route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } });
  });
}

const fill = async (page: Page) => {
  await openRecordRows(page.context());
  await page.goto(`/negocios/${deal.id}`);
  await page.getByRole("button", { name: "Preencher um modelo" }).click();
  const sheet = page.getByRole("dialog", { name: "Preencher um modelo" });
  await sheet.getByLabel("Modelo").selectOption(template.id);
  await expect(sheet.getByRole("button", { name: "Imprimir" })).toBeVisible();
  return sheet;
};

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const where = `${width}px ${colorScheme}`;

    test(`only the filled text goes to paper, whole, at ${where}`, async ({ page, browserName }) => {
      await serve(page);
      await page.setViewportSize({ width, height: 700 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      const sheet = await fill(page);
      await sheet.getByRole("button", { name: `Mostrar CPF de ${longName}` }).click();
      await expect(sheet.getByText("529.982.247-25")).toBeVisible();
      await expectAccessible(page, width);

      await page.emulateMedia({ colorScheme, media: "print" });
      const paper = page.locator("body > [data-print]");
      await expect(paper).toBeVisible();
      await expect(sheet).toBeHidden();
      await expect(paper).toContainText(`Comprador: ${longName}, CPF 529.982.247-25, RG ________ [não mostrado: RG de ${longName}].`);
      await expect(paper).toContainText("Vendedor: ________ [falta: Nome do vendedor].");
      await expect(paper).toContainText("Fim do texto.");
      await expect(paper).toHaveCSS("color", "rgb(0, 0, 0)");
      const readPage = () =>
        page.evaluate(() => {
          const { overflowY, position, backgroundColor } = getComputedStyle(document.body);
          const others = [...document.body.children].filter((child) => !child.matches("[data-print]") && child.checkVisibility());
          return { overflowY, position, backgroundColor, others: others.length };
        });
      // With reduced motion each colour still changes in 0.01 ms, and can be read half way.
      await expect
        .poll(readPage)
        .toEqual({ overflowY: "visible", position: "static", backgroundColor: "rgb(255, 255, 255)", others: 0 });
      if (browserName === "chromium") {
        const pdf = await page.pdf({ format: "A4" });
        expect(pdf.toString("latin1").match(/\/Type\s*\/Page[^s]/g)?.length).toBeGreaterThan(2);
      }

      await page.emulateMedia({ colorScheme, media: "screen" });
      await page.keyboard.press("Escape");
      await expect(sheet).toBeHidden();
      await expect(paper).toHaveCount(0);
    });

    test(`the templates in Configurações have no axe violations at ${where}`, async ({ page }) => {
      await serve(page);
      await page.setViewportSize({ width, height: 700 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/configuracoes");
      await page.getByRole("link", { name: /^Modelos de contrato/ }).click();
      await expect(page.getByText(template.name)).toBeVisible();
      await expectAccessible(page, width);
      if (width < 768) await page.getByRole("button", { name: `Opções de ${template.name}` }).click();
      await page.getByRole("button", { name: `Editar ${template.name}` }).click();
      const sheet = page.getByRole("dialog", { name: "Editar modelo" });
      const text = sheet.getByLabel("Texto");
      await text.fill("Valor:  à vista {xpto}");
      await text.evaluate((area: HTMLTextAreaElement) => area.setSelectionRange(7, 7));
      await sheet.getByRole("group", { name: "Do negócio" }).getByRole("button", { name: "Valor" }).click();
      await expect(text).toHaveValue("Valor: {valor} à vista {xpto}");
      await expect(sheet.getByText(/^Este campo não existe/)).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

test("the copy is the text of the screen", async ({ page, context }) => {
  await allowClipboard(context);
  await serve(page);
  const sheet = await fill(page);
  await sheet.getByRole("button", { name: "Copiar texto" }).click();
  await expect(sheet.getByRole("button", { name: "Copiado" })).toBeVisible();
  const copied = await page.evaluate(() => navigator.clipboard.readText());
  expect(copied).toContain(`CPF ________ [não mostrado: CPF de ${longName}]`);
  expect(copied).toContain("Fim do texto.");
});

test("a page without a text to print goes to paper as before", async ({ page }) => {
  await serve(page, { empty: true });
  await page.goto("/configuracoes/modelos");
  await page.emulateMedia({ media: "print" });
  await expect(page.getByText("Nenhum modelo ainda")).toBeVisible();
});

test("another page prints as before after a filled text was opened and closed", async ({ page }) => {
  await serve(page);
  await page.setViewportSize({ width: 1280, height: 700 });
  const sheet = await fill(page);
  await page.keyboard.press("Escape");
  await expect(sheet).toBeHidden();
  await page.getByRole("link", { name: "Configurações", exact: true }).filter({ visible: true }).first().click();
  const row = page.getByRole("link", { name: /^Modelos de contrato/ });
  await expect(row).toBeVisible();
  await page.emulateMedia({ media: "print" });
  await expect(page.locator("body > [data-print]")).toHaveCount(0);
  await expect(row).toBeVisible();
});

test("large text loses nothing in the templates and in the filled text", async ({ page }) => {
  await largeText(page);
  await serve(page);
  await page.goto("/configuracoes/modelos");
  await expect(page.getByText(template.name)).toBeVisible();
  await expectNothingLost(page);
  await page.getByRole("button", { name: "Novo modelo" }).click();
  await expectNothingLost(page, page.getByRole("dialog").getByRole("button", { name: "Salvar" }));
  await page.keyboard.press("Escape");
  const sheet = await fill(page);
  await expectNothingLost(page, sheet.getByRole("button", { name: "Imprimir" }));
});
