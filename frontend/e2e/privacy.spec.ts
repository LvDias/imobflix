import type { BrowserContext, Page } from "@playwright/test";
import { readFile } from "node:fs/promises";
import type { components } from "../lib/api/schema";
import { dealCounts } from "./deal-counts";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";
import { openRecordRows } from "./record-rows";

test.beforeEach(({ context }) => openRecordRows(context));

type Contact = components["schemas"]["ContactDto"];

const longName = "Bia Inventada de Sobrenome Bastante Comprido Para Caber";
const cpf = "529.982.247-25";
const exported = { contact: { name: longName, document: { number: cpf } }, activities: [] };
const bia: Contact = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  version: 3,
  contact_type: "person",
  name: longName,
  whatsapp: "+5562999990000",
  email: "bia.inventada.com.endereco.comprido@exemplo.com",
  document: { type: "cpf", ending: "25" },
  rg: { ending: "67" },
  rg_issuer: "SSP-GO",
  street: "Rua Exemplo",
  number: "10",
  city: "Goiânia",
  state: "GO",
  profiles: ["buyer", "investor"],
  labels: [],
  source: "agency_list",
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
  notes: "Gosta de varanda.",
};
const other: Contact = {
  ...bia,
  id: "0193e0a0-0000-7000-8000-0000000000b2",
  version: 7,
  name: "Beatriz Inventada",
  whatsapp: "+5562988880000",
  email: "beatriz.outra.com.endereco.comprido@exemplo.com",
  document: null,
  street: "Avenida Inventada de Nome Comprido",
  profession: "Arquiteta",
  notes: "Prefere casa perto da escola, com quintal.",
};
const deal = {
  id: "0193e0a0-0000-7000-8000-0000000000d1",
  version: 1,
  property_title: "Apartamento Exemplo no Residencial Inventado",
  stage_id: "visita",
  value_cents: 35_000_000,
  updated_at: "2026-12-01T15:00:00Z",
  created_at: "2026-12-01T15:00:00Z",
  assignees: [],
  labels: [],
  leads: [],
  is_late: false,
  possible_duplicate: true,
  parties: [{ contact_id: bia.id, role: "buyer", name: longName, whatsapp: bia.whatsapp, is_main: true }],
};
const file = {
  id: "arquivo",
  kind: "contract",
  file_name: "contrato-de-compra-e-venda-assinado-por-todos.pdf",
  content_type: "application/pdf",
  size_bytes: 1_572_864,
  created_at: "2026-12-01T15:00:00Z",
  contact_id: bia.id,
  deal_id: null,
};

async function serve(context: BrowserContext, { retained = false, limited = false, typed }: { retained?: boolean; limited?: boolean; typed?: object } = {}) {
  const people = new Map([bia, other].map((contact) => [contact.id, contact]));
  const merges: unknown[] = [];
  const restored = new Set<string>();
  await context.route("**/api/**", async (route) => {
    const request = route.request();
    const { pathname } = new URL(request.url());
    const path = pathname.replace("/api/", "");
    const method = request.method();
    const list = (data: unknown[]) =>
      route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } });
    const refuse = (status: number, error: object, headers = {}) =>
      route.fulfill({ status, headers, json: { error: { code: "error", field: null, message: "Erro", ...error } } });
    if (path === "me" || path.startsWith("finance")) return route.fallback();
    if (path === "contacts") return list([...people.values()].filter(({ anonymized_on }) => !anonymized_on));
    if (path === "contacts/removed") {
      return list(
        [bia, { ...other, name: longName, whatsapp: "" }]
          .filter(({ id }) => !people.get(id)?.anonymized_on && !restored.has(id))
          .map(({ id, name, whatsapp }) => ({
            id,
            name,
            whatsapp_last_digits: whatsapp.slice(-4) || null,
            removed_at: "2026-12-23T15:00:00Z",
          })),
      );
    }
    if (path === "contacts/matches") {
      return route.fulfill({
        json: { data: [{ id: other.id, name: other.name, whatsapp: bia.whatsapp, reasons: ["whatsapp"] }] },
      });
    }
    if (path === "deals") return route.fulfill({ json: { data: [deal], meta: { page: 1, per_page: 20, total: 1 }, counts: dealCounts([deal]) } });
    if (path === `deals/${deal.id}`) return route.fulfill({ json: { data: deal } });
    if (path.endsWith("/checklist") || path === "labels") return route.fulfill({ json: { data: [] } });
    if (path === "stages") return route.fulfill({ json: { data: [{ id: "visita", name: "Visita", kind: "open" }] } });
    if (path === "contact-documents") return route.fulfill({ json: { data: [file] } });
    if (path === "follow-ups" || path === "members" || /\/(timeline|consents)$/.test(path)) return list([]);
    const [, id = "", action] = path.split("/");
    const contact = people.get(id);
    if (!contact) return refuse(404, { code: "not_found" });
    if (!action) return route.fulfill({ json: { data: contact } });
    if (action === "merge-comparison") return route.fulfill({ json: { data: { different: [] } } });
    if (action === "merge") {
      const body = request.postDataJSON();
      merges.push([id, body]);
      people.delete(body.other_id);
      return route.fulfill({ json: { data: { id, version: 9 } } });
    }
    if (action === "restoration" && method === "GET") {
      const same_whatsapp = [{ id: other.id, name: longName }];
      return route.fulfill({ json: { data: { follow_ups: 3, late_follow_ups: 2, same_whatsapp } } });
    }
    if (action === "restoration") {
      restored.add(id);
      return route.fulfill({ status: 204 });
    }
    if (action === "exports") {
      if (limited) return refuse(429, { code: "rate_limited" }, { "Retry-After": "600" });
      return route.fulfill({ json: { data: { ...exported, ...(typed && { referral: typed }) } } });
    }
    if (action === "anonymize" && method === "GET") {
      const deals_with_other_people = [
        { id: deal.id, property_title: deal.property_title, is_removed: false, has_left: false },
        { id: "removido", property_title: "Casa Exemplo Removida", is_removed: true, has_left: false },
      ];
      return route.fulfill({ json: { data: { rentals: [], erased_rental_files: [], leaving_units: [], deals_with_other_people, properties: [], kept_property_files: [], kept_property_photos: [], erased_property_authorizations: [], kept_property_authorizations: [], arrived_from: [{ departure_id: "saida", contact_id: "la" }] } } });
    }
    if (action === "anonymize") {
      if (retained) return refuse(409, { code: "retention_period", closed_on: "2026-12-22", allowed_on: "2031-12-22" });
      people.set(id, {
        id,
        version: 4,
        contact_type: "person",
        name: "Pessoa removida",
        whatsapp: "",
        profiles: [],
        labels: [],
        first_contact_on: bia.first_contact_on,
        legal_basis: bia.legal_basis,
        anonymized_on: "2026-12-23",
      });
      return route.fulfill({ status: 204 });
    }
    return refuse(404, { code: "not_found" });
  });
  return { merges };
}

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

const record = `/clientes/${bia.id}`;
const privacy = (page: Page) => page.getByRole("region", { name: "Dados e privacidade" });
const start = (page: Page, name: string) => privacy(page).getByRole("button", { name, exact: true }).press("Enter");

async function toResult(page: Page) {
  await start(page, "Unir com outro cadastro");
  const dialog = page.getByRole("dialog", { name: "Unir cadastros" });
  await dialog.getByRole("searchbox").fill("inventada");
  await dialog.getByRole("button", { name: /^Beatriz/ }).press("Enter");
  await expect(dialog.getByText("Vem do outro cadastro")).toBeVisible();
  return dialog;
}

async function expectNothingCut(page: Page) {
  const cut = await page.getByRole("dialog").evaluate((dialog) => {
    const { left, right } = dialog.getBoundingClientRect();
    return [...dialog.querySelectorAll<HTMLElement>("*")]
      // Radix keeps the native input of a radio and of a checkbox invisible, beside the button that is drawn.
      .filter((element) => !element.closest(".sr-only, input[type=radio], input[type=checkbox][aria-hidden=true]"))
      .filter((element) => {
        const box = element.getBoundingClientRect();
        return box.right > right + 1 || box.left < left - 1;
      })
      .map(({ tagName, className, textContent }) => `${tagName} ${className} ${textContent}`);
  });
  expect(cut).toEqual([]);
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`merging has no axe violations at ${width}px ${colorScheme}`, async ({ page, context }) => {
      await serve(context);
      await open(page, record, width, colorScheme);
      await expect(privacy(page).getByRole("button", { name: "Unir com outro cadastro" })).toBeVisible();
      await expectAccessible(page, width);
      const dialog = await toResult(page);
      await expect(dialog.getByRole("heading", { name: "Qual cadastro fica?" })).toBeFocused();
      await expect(dialog.getByRole("table")).toHaveCount(width < 768 ? 0 : 1);
      await expectNothingCut(page);
      await expectAccessible(page, width);
      await dialog.getByRole("button", { name: "Unir cadastros" }).press("Enter");
      await expect(page.getByRole("alertdialog")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`exporting and anonymizing have no axe violations at ${width}px ${colorScheme}`, async ({ page, context }) => {
      await serve(context, { retained: true, limited: true });
      await open(page, record, width, colorScheme);
      await start(page, "Exportar dados");
      const dialog = page.getByRole("dialog");
      await expect(dialog.getByRole("button", { name: /^Abrir/ })).toBeVisible();
      await expect(dialog.getByRole("button", { name: /^Remover/ })).toHaveCount(0);
      await dialog.getByRole("button", { name: "Baixar arquivo" }).press("Enter");
      await expect(dialog.getByText(/limite de 10 exportações por hora. Tente de novo em 10 minutos/)).toBeVisible();
      await expectNothingCut(page);
      await expectAccessible(page, width);
      await dialog.getByRole("button", { name: "Cancelar" }).press("Enter");
      await expect(privacy(page).getByRole("button", { name: "Exportar dados" })).toBeFocused();
      await start(page, "Anonimizar");
      await expect(dialog.getByText("Casa Exemplo Removida")).toBeVisible();
      await expect(dialog.getByRole("checkbox", { name: "O cliente pediu para apagar também na imobiliária" })).not.toBeChecked();
      await dialog.getByRole("button", { name: "Anonimizar" }).press("Enter");
      const problem = dialog.getByText("O nome não confere.");
      await expect(problem).toBeVisible();
      await expect
        .poll(async () => {
          const [text, footer] = await Promise.all(
            [problem, dialog.getByRole("button", { name: "Cancelar" }).locator("..")].map((part) => part.boundingBox()),
          );
          return (footer?.y ?? 0) - ((text?.y ?? 0) + (text?.height ?? 0));
        })
        .toBeGreaterThanOrEqual(0);
      await expectNothingCut(page);
      await expectAccessible(page, width);
      await dialog.getByRole("textbox").fill(longName);
      await dialog.getByRole("textbox").press("Enter");
      await expect(dialog.getByRole("heading", { name: "Ainda não é possível anonimizar" })).toBeFocused();
      await expect(dialog.getByText(/até 22\/12\/2031/)).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`what the file says about who referred is beside the button at ${width}px ${colorScheme}`, async ({ page, context }) => {
      const typed = { recorded_at: "2026-12-10T13:30:00Z", note: "Prima da Rosa. ".repeat(33), invalid_reason: "R".repeat(500) };
      await serve(context, { typed });
      await open(page, record, width, colorScheme);
      await start(page, "Exportar dados");
      const dialog = page.getByRole("dialog");
      await dialog.getByRole("button", { name: "Baixar arquivo" }).press("Enter");
      const download = dialog.getByRole("button", { name: "Baixar mesmo assim" });
      const warning = dialog.getByText(/^O arquivo não diz quem indicou, mas leva a observação e o motivo de não valer/);
      await expect(warning).toBeInViewport({ ratio: 1 });
      await expect(download).toBeInViewport({ ratio: 1 });
      await expect(dialog.getByText(typed.note.trim())).toBeVisible();
      await expectNothingCut(page);
      await expectAccessible(page, width);
    });

    test(`the notice of a duplicate has no axe violations at ${width}px ${colorScheme}`, async ({ page, context }) => {
      await serve(context);
      await open(page, `/negocios/${deal.id}`, width, colorScheme);
      const merge = page.getByRole("button", { name: `Unir cadastros com ${other.name}` });
      await expect(merge).toBeVisible();
      await expectAccessible(page, width);
      await merge.press("Enter");
      const dialog = page.getByRole("dialog", { name: "Unir cadastros" });
      await expect(dialog.getByRole("heading", { name: "Qual cadastro fica?" })).toBeFocused();
      await dialog.getByRole("button", { name: "Cancelar" }).press("Enter");
      await expect(merge).toBeFocused();
    });
  }
}

for (const width of [320, 360, 768, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the removed customers have no axe violations at ${width}px ${colorScheme}`, async ({ page, context }) => {
      await serve(context);
      await open(page, "/clientes/removidos", width, colorScheme);
      const erase = page.getByRole("button", { name: `Anonimizar ${longName}, WhatsApp final 0000` });
      await expect(erase).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
      await expectAccessible(page, width);
      if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/removidos-${width}-${colorScheme}.png`, fullPage: true });
      await erase.press("Enter");
      await expect(page.getByRole("dialog").getByText(/com outro cadastro/)).toBeVisible();
      await expectNothingCut(page);
      await expectAccessible(page, width);
    });
  }
}

test("a removed customer is found and anonymized without leaving the name in the address", async ({ page, context }) => {
  await serve(context);
  await open(page, "/clientes", 1280);
  await page.getByRole("link", { name: "Clientes removidos" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Clientes removidos" })).toBeVisible();
  const searched = page.waitForRequest((request) => request.url().includes("/contacts/removed?text="));
  await page.getByRole("searchbox").fill("inventada");
  await searched;
  await expect(page).toHaveURL("/clientes/removidos");
  await page.getByRole("button", { name: `Anonimizar ${longName}, WhatsApp final 0000` }).click();
  await page.getByRole("dialog").getByRole("textbox").fill(longName);
  await page.getByRole("dialog").getByRole("button", { name: "Anonimizar" }).click();
  await expect(page.getByText("Dados apagados.")).toBeVisible();
  await expect(page).toHaveURL("/clientes/removidos");
  await expect(page.getByRole("button", { name: /^Anonimizar/ })).toHaveCount(1);
  await expect(page.getByText("final 0000")).toHaveCount(0);
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`anonymizing who came from an agency fits at 320px ${colorScheme}`, async ({ page, context }) => {
    await serve(context);
    await open(page, record, 320, colorScheme);
    await start(page, "Anonimizar");
    const box = page.getByRole("checkbox", { name: "O cliente pediu para apagar também na imobiliária" });
    await box.click();
    await expect(box).toBeChecked();
    await expectNothingCut(page);
    await expectAccessible(page, 320);
  });
}

for (const width of [768, 1024]) {
  test(`everything fits at ${width}px`, async ({ page, context }) => {
    await serve(context);
    await open(page, record, width);
    const dialog = await toResult(page);
    await expect(dialog.getByRole("table")).toBeVisible();
    await expectNothingCut(page);
    await dialog.getByRole("button", { name: "Cancelar" }).press("Enter");
    await start(page, "Anonimizar");
    await expect(page.getByText("Casa Exemplo Removida")).toBeVisible();
    await expectNothingCut(page);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
  });
}

test("a merge goes to the record that stayed, and the other tab lets go of the old one", async ({ page, context }) => {
  const { merges } = await serve(context);
  const tab = await context.newPage();
  await open(tab, `/clientes/${other.id}`, 1280);
  await expect(tab.getByRole("heading", { level: 1, name: other.name })).toBeVisible();
  await open(page, record, 360);
  const dialog = await toResult(page);
  await dialog.getByRole("button", { name: "Unir cadastros" }).press("Enter");
  await page.getByRole("alertdialog").getByRole("button", { name: "Unir cadastros" }).press("Enter");
  await expect(page.getByText("Cadastros unidos.")).toBeVisible();
  await expect(page).toHaveURL(record);
  expect(merges).toEqual([[bia.id, { version: 3, other_id: other.id, other_version: 7 }]]);
  await expect(tab.getByRole("heading", { level: 1, name: "Não encontramos este cliente" })).toBeVisible();
  await expect(tab.locator("html")).not.toContainText(other.name);
});

test("nothing of an anonymized person is left in this tab, in another or behind Back", async ({ page, context }) => {
  await serve(context);
  const tab = await context.newPage();
  await open(tab, `${record}#documentos`, 1280);
  await expect(tab.getByRole("heading", { level: 1, name: longName })).toBeVisible();
  await open(page, "/clientes", 1280);
  await page.getByRole("link", { name: longName, exact: true }).click();
  await start(page, "Anonimizar");
  await page.getByRole("dialog").getByRole("textbox").fill(longName.toLowerCase());
  await page.getByRole("dialog").getByRole("textbox").press("Enter");
  await expect(page.getByText("Dados apagados.")).toBeVisible();
  await expect(page).toHaveURL("/clientes");
  await expect(page.getByRole("link", { name: other.name, exact: true })).toBeVisible();
  expect(await page.content()).not.toContain(longName);
  await expect(tab.getByRole("heading", { level: 1, name: "Pessoa removida" })).toBeVisible();
  await expect(tab.getByText("Os dados foram apagados a pedido, em 23/12/2026.")).toBeVisible();
  expect(await tab.content()).not.toContain(bia.email);
  await expectAccessible(tab, 1280);
  await page.goBack();
  await expect(page.getByRole("link", { name: other.name, exact: true })).toBeVisible();
  expect(await page.content()).not.toContain(longName);
  const stored = await page.evaluate(() =>
    JSON.stringify([{ ...localStorage }, { ...sessionStorage }, history.state, location.href]),
  );
  expect(stored).not.toContain("Bia");
});

async function describeIn(tab: Page) {
  await open(tab, `/negocios/${deal.id}`, 1280);
  const description = tab.getByRole("region", { name: "Descrição" });
  await description.getByRole("button", { name: "Adicionar" }).click();
  await description.getByRole("textbox").click();
  await tab.keyboard.type("Texto que ainda não foi salvo");
  const questions: string[] = [];
  tab.on("dialog", (dialog) => {
    questions.push(dialog.type());
    void dialog.dismiss();
  });
  return { questions, text: description.getByRole("textbox") };
}

test("an erasure takes the place of a description being written in another tab, without a question", async ({ page, context }) => {
  await serve(context);
  let isErased = false;
  await context.route(/\/api\/deals(\/[^/]+)?(\?.*)?$/, (route) => {
    if (!isErased) return route.fallback();
    const data = { ...deal, parties: [{ ...deal.parties[0], name: "Pessoa removida", whatsapp: null }] };
    const isList = new URL(route.request().url()).pathname.endsWith("/deals");
    return route.fulfill({ json: isList ? { data: [data], meta: { page: 1, per_page: 20, total: 1 }, counts: dealCounts([data]) } : { data } });
  });
  const tab = await context.newPage();
  const { questions } = await describeIn(tab);
  await page.bringToFront();
  await open(page, record, 1280);
  await start(page, "Anonimizar");
  await page.getByRole("dialog").getByRole("textbox").fill(longName);
  isErased = true;
  await page.getByRole("dialog").getByRole("textbox").press("Enter");
  await expect(page.getByText("Dados apagados.")).toBeVisible();
  await expect(tab.getByText("O que você estava digitando ou enviando pode não ter sido salvo. Confira antes de repetir.")).toBeVisible();
  await expect(tab.getByRole("heading", { level: 1, name: "Pessoa removida" })).toBeVisible();
  await expectForgotten(tab);
  expect(questions).toEqual([]);
});

test("a merge keeps a description being written in another tab, which still asks before it goes", async ({ page, context }) => {
  await serve(context);
  const tab = await context.newPage();
  const { questions, text } = await describeIn(tab);
  const loadedAt = await tab.evaluate(() => performance.timeOrigin);
  await page.bringToFront();
  await open(page, record, 1280);
  const dialog = await toResult(page);
  await dialog.getByRole("button", { name: "Unir cadastros" }).press("Enter");
  await page.getByRole("alertdialog").getByRole("button", { name: "Unir cadastros" }).press("Enter");
  await expect(page.getByText("Cadastros unidos.")).toBeVisible();
  await expect(text).toHaveValue("Texto que ainda não foi salvo");
  expect(questions).toEqual([]);
  await tab.evaluate(() => setTimeout(() => window.location.reload()));
  await expect.poll(() => questions).toEqual(["beforeunload"]);
  await expect(text).toHaveValue("Texto que ainda não foi salvo");
  expect(await tab.evaluate(() => performance.timeOrigin)).toBe(loadedAt);
});

async function expectForgotten(tab: Page) {
  await expect(async () => expect(await tab.content()).not.toContain(longName)).toPass({ timeout: 15_000 });
}

async function anonymize(page: Page) {
  await open(page, record, 1280);
  await start(page, "Anonimizar");
  await page.getByRole("dialog").getByRole("textbox").fill(longName);
  await page.getByRole("dialog").getByRole("textbox").press("Enter");
  await expect(page.getByText("Dados apagados.")).toBeVisible();
}

async function serveCommissions(context: BrowserContext) {
  const answers = { buyer: longName, wait: Promise.resolve() };
  await context.route("**/api/finance/commissions?*", async (route) => {
    const buyer_name = answers.buyer;
    await answers.wait;
    const commission: components["schemas"]["CommissionDto"] = {
      id: "comissao",
      version: 1,
      status: "to_review",
      deal: { id: deal.id, property_title: deal.property_title, buyer_name, can_open: true },
      closed_on: "2026-12-20",
      sale_value: 50_000_000,
      fee: 2_500_000,
      fee_percentage: "5.0000",
      entries: { settled_count: 0, pending_count: 0, received: 0, pending: 0 },
      has_other_issue: false,
    };
    await route.fulfill({
      json: { data: [commission], meta: { page: 1, per_page: 20, total: 1 }, counts: { to_review: 1, issues: 0 } },
    });
  });
  return answers;
}

for (const isHidden of [false, true]) {
  const state = isHidden ? "hidden in the document" : "on the screen";
  test(`commissions ${state} of another tab do not show the old name after an erasure`, async ({ page, context }) => {
    await serve(context);
    const answers = await serveCommissions(context);
    const tab = await context.newPage();
    await open(tab, "/financeiro/comissoes", 1280);
    await expect(tab.getByText(longName).first()).toBeVisible();
    if (isHidden) {
      await tab.getByRole("link", { name: "Configurações" }).click();
      await expect(tab.getByRole("heading", { level: 1, name: "Configurações" })).toBeVisible();
      expect(await tab.content()).toContain(longName);
    }
    let answer = () => {};
    answers.wait = new Promise<void>((resolve) => (answer = resolve));
    answers.buyer = "Pessoa removida";
    await anonymize(page);
    if (isHidden) await tab.goBack();
    await expectForgotten(tab);
    answer();
    await expect(tab.getByText("Pessoa removida").first()).toBeVisible({ timeout: 15_000 });
    await expectForgotten(tab);
  });
}

for (const [place, path, minutes] of [
  ["the record", record, 0],
  ["the record, long after its data was dropped", record, 6],
  ["commissions", "/financeiro/comissoes", 0],
] as const) {
  test(`${place} hidden in the document of another tab goes away with an erasure`, async ({ page, context }) => {
    await serve(context);
    const answers = await serveCommissions(context);
    const tab = await context.newPage();
    await tab.clock.install();
    await open(tab, path, 1280);
    await expect(tab.getByText(longName).first()).toBeVisible();
    await tab.getByRole("link", { name: "Configurações" }).click();
    await expect(tab.getByRole("heading", { level: 1, name: "Configurações" })).toBeVisible();
    await tab.clock.runFor(minutes * 60_000);
    expect(await tab.content()).toContain(longName);
    answers.buyer = "Pessoa removida";
    await anonymize(page);
    await expectForgotten(tab);
    await expect(tab.getByRole("heading", { level: 1, name: "Configurações" })).toBeVisible();
  });
}

test("the fees of the rentals name no customer, and an erasure in another tab leaves them as they are", async ({ page, context }) => {
  await serve(context);
  await context.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, rental_fees_enabled: true } } }));
  await context.route("**/api/finance/rental-fees?*", (route) =>
    route.fulfill({
      json: {
        data: [
          {
            id: "taxa",
            status: "to_review",
            kind: "administration",
            property_code: "IM-0042",
            month: "2026-11",
            happened_on: "2026-12-10",
            amount: 25_000,
          },
        ],
        meta: { page: 1, per_page: 20, total: 1 },
        counts: { to_review: 1, issues: 0 },
      } satisfies components["schemas"]["RentalFeeListResponse"],
    }),
  );
  const tab = await context.newPage();
  await open(tab, "/financeiro/taxas-de-aluguel", 1280);
  const fee = tab.getByText("IM-0042 · novembro de 2026");
  await expect(fee).toBeVisible();
  await anonymize(page);
  await expect(fee).toBeVisible();
  expect(await tab.content()).not.toContain(longName);
});

test("going back to commissions after an erasure in the same tab does not show the old name", async ({ page, context }) => {
  await serve(context);
  const answers = await serveCommissions(context);
  await open(page, "/financeiro/comissoes", 1280);
  await expect(page.getByText(longName).first()).toBeVisible();
  await page.getByRole("link", { name: "Clientes" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Clientes" })).toBeVisible();
  await page.getByRole("link", { name: longName, exact: true }).click();
  await start(page, "Anonimizar");
  await page.getByRole("dialog").getByRole("textbox").fill(longName);
  let answer = () => {};
  answers.wait = new Promise<void>((resolve) => (answer = resolve));
  answers.buyer = "Pessoa removida";
  await page.getByRole("dialog").getByRole("textbox").press("Enter");
  await expect(page.getByText("Dados apagados.")).toBeVisible();
  await page.goBack();
  await expect(page.getByRole("link", { name: other.name, exact: true })).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL("/financeiro/comissoes");
  await expectForgotten(page);
  answer();
  await expect(page.getByText("Pessoa removida").first()).toBeVisible({ timeout: 15_000 });
  await expectForgotten(page);
});

test("a tab that already left the record keeps nothing of it in hidden pages", async ({ page, context }) => {
  await serve(context);
  const tab = await context.newPage();
  await open(tab, "/clientes", 1280);
  await tab.getByRole("link", { name: longName, exact: true }).click();
  await expect(tab.getByRole("heading", { level: 1, name: longName })).toBeVisible();
  await tab.getByRole("link", { name: "Configurações" }).click();
  await expect(tab.getByRole("heading", { level: 1, name: "Configurações" })).toBeVisible();
  await open(page, record, 1280);
  await start(page, "Anonimizar");
  await page.getByRole("dialog").getByRole("textbox").fill(longName);
  await page.getByRole("dialog").getByRole("textbox").press("Enter");
  await expect(page.getByText("Dados apagados.")).toBeVisible();
  await expect(tab).toHaveURL("/configuracoes");
  await tab.goBack();
  await expect(tab.getByRole("heading", { level: 1, name: "Pessoa removida" })).toBeVisible({ timeout: 15_000 });
  await expectForgotten(tab);
  await tab.goBack();
  await expect(tab.getByRole("link", { name: other.name, exact: true })).toBeVisible({ timeout: 15_000 });
  await expectForgotten(tab);
});

test("the export is a file with no name in it, and nothing stays in the browser", async ({ page, context }) => {
  await serve(context);
  await page.addInitScript(() => {
    const revoke = URL.revokeObjectURL.bind(URL);
    const later = window.setTimeout.bind(window);
    Object.assign(window, { revoked: 0 });
    URL.revokeObjectURL = (url) => {
      Object.assign(window, { revoked: 1 });
      revoke(url);
    };
    window.setTimeout = ((run: () => void, delay?: number) =>
      later(run, delay === 40_000 ? 500 : delay)) as typeof window.setTimeout;
  });
  await open(page, record, 360);
  await start(page, "Exportar dados");
  const waiting = page.waitForEvent("download");
  await page.getByRole("button", { name: "Baixar arquivo" }).press("Enter");
  const download = await waiting;
  expect(download.suggestedFilename()).toBe("dados-do-cliente.json");
  expect(JSON.parse(await readFile(await download.path(), "utf8"))).toEqual(exported);
  await expect(page.getByText("Arquivo baixado.")).toBeVisible();
  await expect.poll(() => page.evaluate(() => (window as unknown as { revoked: number }).revoked)).toBe(1);
  const stored = await page.evaluate(async () =>
    JSON.stringify([{ ...localStorage }, { ...sessionStorage }, history.state, location.href, await caches.keys()]),
  );
  expect(stored).not.toContain("529");
  expect(await page.content()).not.toContain(cpf);
});

test("a file that waits to be read is only saved by the second press, and closing leaves nothing of it", async ({ page, context }) => {
  const typed = { recorded_at: "2026-12-10T13:30:00Z", note: "Prima da Rosa Exemplo.", invalid_reason: null };
  await serve(context, { typed });
  await page.addInitScript(() => {
    const create = URL.createObjectURL.bind(URL);
    Object.assign(window, { files: 0 });
    URL.createObjectURL = (file) => {
      if (file instanceof Blob && file.type === "application/json") Object.assign(window, { files: 1 });
      return create(file);
    };
  });
  const files = () => page.evaluate(() => (window as unknown as { files: number }).files);
  const downloads: unknown[] = [];
  page.on("download", (download) => downloads.push(download));
  await open(page, record, 360);
  const dialog = page.getByRole("dialog");
  const prepare = async () => {
    await start(page, "Exportar dados");
    await expect(dialog.getByText(typed.note)).toHaveCount(0);
    await dialog.getByRole("button", { name: "Baixar arquivo" }).press("Enter");
    await expect(dialog.getByText(typed.note)).toBeVisible();
  };
  await prepare();
  await dialog.getByRole("button", { name: "Cancelar" }).press("Enter");
  await expect(dialog).toBeHidden();
  expect(await page.content()).not.toContain(typed.note);
  const stored = await page.evaluate(async () =>
    JSON.stringify([{ ...localStorage }, { ...sessionStorage }, history.state, location.href, await caches.keys()]),
  );
  expect(stored).not.toContain(typed.note);
  expect([downloads.length, await files()]).toEqual([0, 0]);

  await prepare();
  expect([downloads.length, await files()]).toEqual([0, 0]);
  const waiting = page.waitForEvent("download");
  await dialog.getByRole("button", { name: "Baixar mesmo assim" }).press("Enter");
  expect(JSON.parse(await readFile(await (await waiting).path(), "utf8"))).toEqual({ ...exported, referral: typed });
});

test("an export cancelled while the sheet is still closing downloads nothing", async ({ page, context }) => {
  await serve(context);
  let answer = () => {};
  const held = new Promise<void>((resolve) => (answer = resolve));
  await context.route("**/exports", async (route) => {
    await held;
    await route.fulfill({ json: { data: {} } }).catch(() => {});
  });
  await open(page, record, 1280);
  await page.emulateMedia({ reducedMotion: "no-preference" });
  const downloads: unknown[] = [];
  page.on("download", (download) => downloads.push(download));
  await start(page, "Exportar dados");
  await page.getByRole("button", { name: "Baixar arquivo" }).press("Enter");
  await expect(page.getByRole("button", { name: "Preparando…" })).toBeVisible();
  await page.getByRole("dialog").getByRole("button", { name: "Cancelar" }).press("Enter");
  answer();
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(privacy(page).getByRole("button", { name: "Exportar dados" })).toBeFocused();
  await expect(page.getByText("Arquivo baixado.")).toHaveCount(0);
  expect(downloads).toEqual([]);
});

for (const place of [record, `/negocios/${deal.id}`]) {
  test(`a comment being typed in ${place} of another tab survives a merge`, async ({ page, context }) => {
    await serve(context);
    const tab = await context.newPage();
    await open(tab, place, 1280);
    if (place !== record) await expect(tab.getByRole("button", { name: /^Unir cadastros/ })).toBeVisible();
    await tab.getByRole("button", { name: "Registrar contato" }).click();
    await tab.getByLabel("Detalhes (opcional)").fill("Combinou a visita");
    await open(page, record, 1280);
    const dialog = await toResult(page);
    await dialog.getByRole("button", { name: "Unir cadastros" }).press("Enter");
    const refreshed = tab.waitForResponse((response) => response.url().endsWith(place === record ? `/api/contacts/${bia.id}` : `/api/deals/${deal.id}`));
    await page.getByRole("alertdialog").getByRole("button", { name: "Unir cadastros" }).press("Enter");
    await expect(page.getByText("Cadastros unidos.")).toBeVisible();
    await refreshed;
    await expect(tab.getByLabel("Detalhes (opcional)")).toHaveValue("Combinou a visita");
  });
}

for (const destination of ["/clientes", `/negocios/${deal.id}`]) {
  test(`who goes back to ${destination} while it is being erased is told that it worked`, async ({ page, context }) => {
    await serve(context);
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    await context.route("**/anonymize", async (route) => {
      if (route.request().method() === "POST") await held;
      await route.fallback();
    });
    await open(page, destination, 1280);
    await page.getByRole("link", { name: longName, exact: true }).first().click();
    await start(page, "Anonimizar");
    await page.getByRole("dialog").getByRole("textbox").fill(longName);
    await page.getByRole("dialog").getByRole("textbox").press("Enter");
    await expect(page.getByRole("button", { name: "Anonimizando…" })).toBeVisible();
    await page.goBack();
    await expect(page).toHaveURL(destination);
    await expect(page.getByRole("dialog")).toBeHidden();
    answer();
    await expect(page.getByText("Dados apagados.")).toBeVisible();
  });
}

test("who goes back to the list reads it again when the answer of an erasure is lost", async ({ page, context }) => {
  await serve(context);
  let lose = () => {};
  const held = new Promise<void>((resolve) => (lose = resolve));
  let isErased = false;
  await context.route("**/anonymize", async (route) => {
    if (route.request().method() === "GET") return route.fallback();
    await held;
    isErased = true;
    await route.abort();
  });
  await context.route("**/api/contacts?*", (route) =>
    route.fulfill({
      json: { data: isErased ? [other] : [bia, other], meta: { page: 1, per_page: 20, total: isErased ? 1 : 2 } },
    }),
  );
  await open(page, "/clientes", 1280);
  await page.getByRole("link", { name: longName, exact: true }).click();
  await start(page, "Anonimizar");
  await page.getByRole("dialog").getByRole("textbox").fill(longName);
  await page.getByRole("dialog").getByRole("textbox").press("Enter");
  await expect(page.getByRole("button", { name: "Anonimizando…" })).toBeVisible();
  await page.goBack();
  await expect(page.getByRole("link", { name: longName, exact: true })).toBeVisible();
  lose();
  await expect(page.getByText("Não deu para confirmar se foi feito. Confira em Clientes.")).toBeVisible();
  await expect(page.getByRole("link", { name: longName, exact: true })).toHaveCount(0);
  await expect(page.getByRole("link", { name: other.name, exact: true })).toBeVisible();
});

for (const width of [360, 1280]) {
  test(`removing a customer that is not found says so until it is closed, over the list, at ${width}px`, async ({ page, context }) => {
    await serve(context);
    let isGone = false;
    await context.route(`**/api/contacts/${bia.id}`, (route) => {
      if (route.request().method() === "DELETE") isGone = true;
      if (!isGone) return route.fallback();
      return route.fulfill({ status: 404, json: { error: { code: "not_found", field: null, message: "Não encontrado" } } });
    });
    await context.route("**/api/contacts?*", (route) => {
      const data = isGone ? [other] : [bia, other];
      return route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } });
    });
    await open(page, "/clientes", width);
    await page.getByRole("link", { name: longName, exact: true }).click();
    await start(page, "Remover cliente");
    await page.getByRole("alertdialog").getByRole("button", { name: /^Remover/ }).press("Enter");
    const notice = page.locator("[data-sonner-toast]");
    await expect(notice).toContainText("Não encontramos este cliente. Ele pode já ter sido removido ou ter saído da sua lista.");
    await expect(page).toHaveURL(/\/clientes$/);
    await expect(page.getByRole("link", { name: other.name, exact: true })).toBeVisible();
    await expect(page.getByRole("link", { name: longName, exact: true })).toHaveCount(0);
    // Longer than a notice that leaves by itself.
    await page.waitForTimeout(6_000);
    await expect(notice).toBeInViewport({ ratio: 1 });
    await expect(page.getByText("Cliente removido.")).toHaveCount(0);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    await expectAccessible(page, width);
    await notice.getByRole("button", { name: "Fechar" }).click();
    await expect(notice).toHaveCount(0);
  });
}

test("without the permission there is no way to these actions", async ({ page, context }) => {
  await serve(context);
  const permissions = ["customer:read", "customer:write", "customer:document"];
  await context.route("**/api/me", (route) =>
    route.fulfill({ json: { data: { ...owner, workspace: { ...owner.workspace, permissions } } } }),
  );
  await open(page, record, 1280);
  // The first, without text, opens the row.
  await expect(privacy(page).getByRole("button")).toHaveText(["", "Remover cliente"]);
  await page.goto(`/negocios/${deal.id}`);
  await expect(page.getByText(/peça ao titular da conta para unir/)).toBeVisible();
  await expect(page.getByRole("button", { name: /^Unir cadastros/ })).toHaveCount(0);
});

for (const width of [360, 1280]) {
  test(`on a page stopped by a switch, only what was typed stays, and an erasure drops it at ${width}px`, async ({ page, context }) => {
    await serve(context);
    const workspaces = [
      { id: owner.workspace!.id, name: "Conta Exemplo A", kind: "individual", role: "owner" },
      { id: "0193e0a0-0000-7000-8000-0000000000f2", name: "Conta Exemplo B", kind: "agency", role: "broker" },
    ];
    let active = workspaces[0].id;
    await context.route("**/api/me", (route) =>
      route.fulfill({ json: { data: { ...owner, workspace: { ...owner.workspace!, id: active }, workspaces } } }),
    );
    const stop = async () => {
      active = workspaces[1].id;
      await page.evaluate(() => window.dispatchEvent(new Event("focus")));
      await expect(page.getByRole("alert").filter({ hasText: "Esta página é da conta Conta Exemplo A" })).toBeVisible();
    };
    const dialog = page.getByRole("dialog");

    for (const action of ["Unir com outro cadastro", "Exportar dados"]) {
      active = workspaces[0].id;
      await open(page, record, width);
      await start(page, action);
      await expect(dialog).toBeVisible();
      await stop();
      await expect(dialog).toHaveCount(0);
      await expect(page.getByRole("heading", { level: 1, name: longName })).toBeVisible();
    }

    active = workspaces[0].id;
    await open(page, record, width);
    await start(page, "Anonimizar");
    await dialog.getByRole("textbox").fill("Bia Inv");
    await stop();
    await expect(dialog.getByRole("textbox")).toHaveValue("Bia Inv");
    await expect(dialog.getByRole("textbox")).not.toBeEditable();
    await expect(dialog.getByRole("button", { name: "Anonimizar" })).toBeDisabled();
    await expectAccessible(page, width);

    const tab = await context.newPage();
    // Not /entrar, which leaves for Início when there is a session.
    await tab.goto("/termos");
    await tab.evaluate((id) => new BroadcastChannel("customer-erasure").postMessage({ id, reason: "anonymized" }), bia.id);
    await expect(page.getByRole("alert").filter({ hasText: "Esta página é da conta" })).toHaveCount(0);
    await expect(page).toHaveURL("/");
    expect(await page.content()).not.toContain(longName);
  });
}

for (const [what, channel, message] of [
  ["an erasure", "customer-erasure", { id: bia.id, reason: "anonymized" }],
  ["another person", "session", "person"],
] as const) {
  test(`${what} announced in the instant the page stops drops its copy`, async ({ page, context }) => {
    await serve(context);
    const workspaces = [
      { id: owner.workspace!.id, name: "Conta Exemplo A", kind: "individual", role: "owner" },
      { id: "0193e0a0-0000-7000-8000-0000000000f2", name: "Conta Exemplo B", kind: "agency", role: "broker" },
    ];
    let active = workspaces[0].id;
    await context.route("**/api/me", (route) =>
      route.fulfill({ json: { data: { ...owner, workspace: { ...owner.workspace!, id: active }, workspaces } } }),
    );
    await page.addInitScript(
      ([name, data]) => {
        const other = new BroadcastChannel(name);
        new MutationObserver((_, observer) => {
          if (!document.querySelector("[data-account-changed]")) return;
          observer.disconnect();
          sessionStorage.setItem("posted", "yes");
          other.postMessage(data);
        }).observe(document, { childList: true, subtree: true });
      },
      [channel, message] as const,
    );
    await open(page, record, 1280);
    await expect(page.getByRole("heading", { level: 1, name: longName })).toBeVisible();
    active = workspaces[1].id;
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(page).toHaveURL("/");
    expect(await page.evaluate(() => sessionStorage.getItem("posted"))).toBe("yes");
    expect(await page.content()).not.toContain(longName);
  });
}

for (const width of [320, 360, 768, 1024, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`restores a removed customer after the question at ${width}px ${colorScheme}`, async ({ page, context }) => {
      await serve(context);
      await open(page, "/clientes/removidos", width, colorScheme);
      const restore = page.getByRole("button", { name: `Restaurar ${longName}, WhatsApp final 0000` });
      await expect(restore).toBeVisible();
      await expect(page.getByRole("button", { name: `Anonimizar ${longName}, WhatsApp final 0000` })).toBeInViewport({ ratio: 1 });
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
      await restore.press("Enter");
      const dialog = page.getByRole("dialog", { name: `Restaurar ${longName}?` });
      await expect(dialog.getByRole("heading", { name: `Restaurar ${longName}?` })).toBeFocused();
      await expect(dialog.getByText("Só faça isto se a pessoa não pediu para sair.")).toBeVisible();
      await expect(dialog.getByText("3 follow-ups abertos voltam para a Agenda, 2 já atrasados.")).toBeVisible();
      await expect(dialog.getByRole("link", { name: longName })).toBeVisible();
      await expectNothingCut(page);
      await expectAccessible(page, width);
      if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/restaurar-${width}-${colorScheme}.png` });
      await dialog.getByRole("button", { name: "Cancelar" }).press("Enter");
      await expect(restore).toBeFocused();
      await restore.press("Enter");
      await dialog.getByRole("button", { name: "Restaurar", exact: true }).press("Enter");
      await expect(page.getByText("Cliente restaurado.")).toBeVisible();
      await expect(restore).toHaveCount(0);
      const next = page.getByRole(width < 768 ? "listitem" : "row").filter({ hasText: longName });
      await expect(next).toBeFocused();
      await expect(next.getByRole("button", { name: /^Restaurar .* removido em 23\/12\/2026$/ })).toBeVisible();
    });
  }
}
