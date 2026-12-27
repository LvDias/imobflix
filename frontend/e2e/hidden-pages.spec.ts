import type { Page, Request as Sent, Response as Answer } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { dealCounts } from "./deal-counts";
import { expectAccessible } from "./axe";
import { openAll, openRecordRows } from "./record-rows";
import { expect, owner, test } from "./test";

test.beforeEach(({ context }) => openRecordRows(context));

test.describe.configure({ mode: "parallel" });

// Next keeps the pages left behind in the document, hidden. Each control is the same scene without one of them.

type Schemas = components["schemas"];
type Request = NonNullable<Schemas["ContactOriginDto"]["open_request"]>;

const caio = { id: "membro-caio", name: "Caio Teste", role: "broker" as const };
const davi = { id: "membro-davi", name: "Davi Teste", role: "broker" as const };
const ana = { id: "membro-ana", name: "Ana Exemplo", role: "owner" as const };
const uuid = (tail: string) => `0193e0a0-0000-7000-8000-0000000000${tail}`;
const request = (id: string, over: Partial<Request> = {}): Request => ({
  id,
  to: "agency",
  requested_by_id: ana.id,
  reason: null,
  created_at: "2026-12-23T15:00:00Z",
  can_answer: true,
  can_cancel: false,
  ...over,
});
const contact = (tail: string, name: string, open_request?: Request): Schemas["ContactDto"] => ({
  id: uuid(tail),
  version: 3,
  contact_type: "person",
  name,
  whatsapp: "+5562999990000",
  profiles: ["buyer"],
  labels: [],
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
  origin: { ownership: "broker", owner_id: caio.id, assignee_id: davi.id, changed_by_others: [], repeated: [], open_request },
});
const stages: Schemas["StageDto"][] = [
  { id: uuid("f1"), kind: "new", name: "Novo" },
  { id: uuid("f2"), kind: "open", name: "Visita" },
];
const card = (tail: string, name: string, stage = 0): Schemas["DealCardDto"] => ({
  id: uuid(tail),
  version: 1,
  stage_id: stages[stage]?.id ?? "",
  customer: { contact_id: uuid("b1"), name },
  property_title: null,
  value_cents: null,
  labels: [],
  assignees: [],
  checklist: { done: 0, total: 0 },
  next_action: null,
  due_on: null,
  is_late: false,
  has_removed_floor_plan: false,
  possible_duplicate: false,
  stopped_days: null,
  updated_at: "2026-12-20T15:00:00Z",
});
const deal = (tail: string, name: string): Schemas["DealDto"] => ({
  ...card(tail, name),
  development: null,
  floor_plan: null,
  fee: null,
  contract_url: null,
  description: null,
  erasure_request_ids: [],
  is_link_unavailable: false,
  leads: [],
  missing: null,
  parties: [{ contact_id: uuid(tail === "d1" ? "b1" : "b2"), name, role: "buyer", is_main: true, whatsapp: "+5562999990000" }],
  created_at: "2026-12-01T15:00:00Z",
});
const erasure: Schemas["ErasureDto"] = {
  id: "apagar-1",
  contact_id: uuid("b1"),
  contact_name: "Bia Teste",
  is_contact_removed: false,
  broker_id: caio.id,
  requested_by_id: ana.id,
  reason: "A pessoa pediu.",
  status: "open",
  created_at: "2026-12-23T15:00:00Z",
  contest_until: "2099-01-03",
  attach_needs_password: false,
  can_contest: true,
  can_attach: false,
  can_cancel: false,
  can_open_document: false,
  can_answer_closing: false,
  closings: [],
  is_late: false,
  nobody_can_answer: false,
  is_only_agency_copy: false, waits_for_answer: false, waits_for_property_copy: false,
};

const nothingElse = {
  rentals: [], erased_rental_files: [], leaving_units: [],
  deals_with_other_people: [], same_person: [], arrived_from: [], properties: [],
  kept_property_files: [], kept_property_photos: [], kept_property_authorizations: [], erased_property_authorizations: [], erases_waiting_files: false, waits_for_rental: false,
};

type Reply = { status?: number; json?: unknown } | undefined;
type Special = (path: string, method: string, query: URLSearchParams) => Reply | Promise<Reply>;

async function serve(
  page: Page,
  { reader = caio as typeof caio | typeof ana, contacts = [contact("b1", "Bia Teste"), contact("b2", "Leo Teste")], special = (() => undefined) as Special } = {},
) {
  const current = owner.workspace;
  if (!current) throw new Error("the account of the tests is missing");
  const permissions = reader === ana ? current.permissions : ["customer:read", "customer:write", "customer:document"];
  const deals = [card("d1", "Bia Teste"), card("d2", "Leo Teste", 1)];
  await page.route("**/api/**", async (route) => {
    const call = route.request();
    const url = new URL(call.url());
    const path = url.pathname.replace("/api/", "");
    const own = await special(path, call.method(), url.searchParams);
    if (own) return route.fulfill(own);
    const reply = (data: unknown) => route.fulfill({ json: { data } });
    if (path.endsWith("/erasure-items")) {
      return reply({ properties: [], erased_rental_files: [], leaving_units: [], kept_property_files: [], kept_property_photos: [], erased_property_authorizations: [], kept_property_authorizations: [] } satisfies Schemas["ErasureItemsDto"]);
    }
    const list = (data: unknown[]) => route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } });
    if (path === "me") {
      const workspaces = [{ id: current.id, name: "Imobiliária Exemplo", kind: "agency", role: reader.role }];
      return reply({ ...owner, workspaces, workspace: { ...current, role: reader.role, permissions } });
    }
    if (path === "profile") return reply({ missing_publishing_items: [], steps: [] });
    if (path === "members") return list([ana, caio, davi].map((one) => ({ ...one, is_current_user: one.id === reader.id })));
    const found = contacts.find(({ id }) => path === `contacts/${id}`);
    if (found) return reply(found);
    if (path === "contacts") return list(contacts);
    if (path === "stages") return reply(stages);
    if (path === "deals/board") {
      return reply(stages.map((stage) => {
        const rows = deals.filter(({ stage_id }) => stage_id === stage.id);
        return { stage, total: rows.length, deals: rows };
      }));
    }
    if (path === "deals") return route.fulfill({ json: { data: deals, meta: { page: 1, per_page: 20, total: deals.length }, counts: dealCounts(deals) } });
    const opened = deals.find(({ id }) => path === `deals/${id}`);
    if (opened) return reply(deal(opened.id.slice(-2), opened.customer.name));
    if (path.endsWith("/checklist") || ["contact-documents", "labels"].includes(path)) return reply([]);
    if (path.endsWith("/previews")) return route.fulfill({ body: "", contentType: "application/octet-stream" });
    if (path === "assistant") return route.fulfill({ status: 404, json: { error: { code: "not_found", field: null, message: "Não existe" } } });
    if (call.method() === "GET") return list([]);
    return route.fulfill({ status: 204 });
  });
}

// Whether each element with the id is drawn, in the order of the document: getElementById returns the first.
const copies = (page: Page, id: string) =>
  page.evaluate((id) => [...document.querySelectorAll(`[id="${id}"]`)].map((element) => element.checkVisibility()), id);
const focused = (page: Page) =>
  page.evaluate(() => {
    const element = document.activeElement;
    if (!element || element === document.body) return "body";
    return `${element.tagName.toLowerCase()}: ${element.textContent?.trim().slice(0, 60)}`;
  });
const title = (page: Page, name: string) => page.getByRole("heading", { level: 1, name });
const attendance = (page: Page) => page.getByRole("region", { name: "Atendimento" });
// Links of the application: page.goto would load a new document, without hidden pages.
async function toList(page: Page) {
  await page.getByRole("link", { name: "Clientes", exact: true }).filter({ visible: true }).first().click();
  await expect(title(page, "Clientes")).toBeVisible();
}
async function toContact(page: Page, name: string) {
  await page.getByRole("link", { name }).filter({ visible: true }).first().click();
  await expect(title(page, name)).toBeVisible();
}

test.describe("the page on screen has the element: it wins over the hidden one", () => {
  test("board: one copy of each stage, and Pular para, Etapa and Mover land on it", async ({ page }) => {
    await serve(page);
    await page.setViewportSize({ width: 360, height: 800 });
    await page.goto("/negocios");
    for (const name of ["Bia Teste", "Leo Teste"]) {
      await page.getByRole("link", { name }).filter({ visible: true }).click();
      await expect(title(page, "Negócios")).toBeHidden();
      expect(await copies(page, `etapa-${stages[1]?.id}`)).toEqual([false]);
      await page.goBack();
      await expect(title(page, "Negócios")).toBeVisible();
      expect(await copies(page, `etapa-${stages[1]?.id}`)).toEqual([true]);
    }
    await page.getByRole("link", { name: "Pular para Visita" }).focus();
    await page.keyboard.press("Enter");
    expect(await focused(page)).toBe("h2: Visita");
    await page.getByLabel("Etapa").selectOption({ label: "Visita (1)" });
    await expect(page.getByRole("region", { name: "Visita" })).toBeInViewport({ ratio: 0.9 });
    const move = page.getByRole("button", { name: "Mover negócio de Leo Teste" });
    await move.click();
    await expect(page.getByRole("dialog")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(move).toBeFocused();
    await page.getByRole("link", { name: "Lista", exact: true }).click();
    await expect.poll(() => copies(page, "lista-de-negocios")).toEqual([true]);
    expect(await copies(page, `etapa-${stages[1]?.id}`)).toEqual([]);
  });

  test("record: Ir para lands on the customer on screen, also going back", async ({ page }) => {
    await serve(page);
    await page.setViewportSize({ width: 360, height: 800 });
    await page.goto("/clientes");
    await toContact(page, "Bia Teste");
    await page.goBack();
    await toContact(page, "Leo Teste");
    const jump = async (name: string) => {
      expect(await copies(page, "endereco")).toEqual([true, false]);
      expect(await page.evaluate(() => document.querySelector("h1")?.checkVisibility())).toBe(true);
      await page.getByLabel("Ir para").filter({ visible: true }).selectOption({ label: "Endereço" });
      await page.getByRole("button", { name: "Ir para a seção" }).click();
      await expect(page.getByRole("heading", { name: "Endereço" })).toBeFocused();
      await expect(title(page, name)).toHaveCount(1);
    };
    await jump("Leo Teste");
    await page.goBack();
    await toContact(page, "Bia Teste");
    await jump("Bia Teste");
  });
});

test.describe("only the hidden page has the element", () => {
  for (const failsBefore of [false, true]) {
    test(`aviso-do-pedido: cancelling Aceitar returns to the button, ${failsBefore ? "after a failure in another customer" : "control"}`, async ({ page }) => {
      await serve(page, {
        contacts: [contact("b1", "Bia Teste", request("p1")), contact("b2", "Leo Teste", request("p2"))],
        special: (path) =>
          path.endsWith("/refuse")
            ? { status: 409, json: { error: { code: "conflict", field: null, message: "Mudou" } } }
            : undefined,
      });
      await page.goto("/clientes");
      await toContact(page, "Bia Teste");
      if (failsBefore) {
        await attendance(page).getByRole("button", { name: "Recusar" }).click();
        await page.getByRole("alertdialog").getByRole("button", { name: "Recusar pedido" }).click();
        await expect(page.getByText("O cliente mudou. Confira e tente de novo.")).toBeVisible();
      }
      await toList(page);
      await toContact(page, "Leo Teste");
      expect(await copies(page, "aviso-do-pedido")).toEqual(failsBefore ? [false] : []);
      await attendance(page).getByRole("button", { name: "Aceitar" }).click();
      await page.getByRole("alertdialog").getByRole("button", { name: "Cancelar" }).click();
      await expect(page.getByRole("alertdialog")).toHaveCount(0);
      await expect.poll(() => focused(page)).toBe("button: Aceitar");
    });
  }

  for (const isRepeatedBefore of [false, true]) {
    test(`cadastro-repetido: Ver cadastro repetido without the notice, ${isRepeatedBefore ? "with the notice in another customer" : "control"}`, async ({ page }) => {
      const bia = contact("b1", "Bia Teste");
      if (bia.origin && isRepeatedBefore) {
        bia.origin.repeated = [{ id: uuid("b3"), name: "Bia Repetida", owner_id: davi.id, assignee_id: null }];
      }
      await serve(page, {
        reader: ana,
        contacts: [bia, contact("b2", "Leo Teste")],
        special: (path, method) =>
          method !== "GET" && path.startsWith(`contacts/${uuid("b2")}`)
            ? { status: 409, json: { error: { code: "refused", field: null, message: "Há um cadastro repetido." } } }
            : undefined,
      });
      await page.goto("/clientes");
      await toContact(page, "Bia Teste");
      await toList(page);
      await toContact(page, "Leo Teste");
      expect(await copies(page, "cadastro-repetido")).toEqual(isRepeatedBefore ? [false] : []);
      await attendance(page).getByRole("button", { name: "Trocar responsável" }).click();
      const sheet = page.getByRole("dialog", { name: "Trocar responsável" });
      await sheet.getByRole("radio", { name: "Sem responsável" }).click();
      await sheet.getByRole("button", { name: "Salvar" }).click();
      await sheet.getByRole("button", { name: "Ver cadastro repetido" }).click();
      await expect(sheet).toHaveCount(0);
      await expect.poll(() => focused(page)).toBe("h2: Atendimento");
    });
  }

  for (const waitsBefore of [false, true]) {
    test(`pedido-aberto: asked, but reading again fails, ${waitsBefore ? "with a request in another customer" : "control"}`, async ({ page }) => {
      let isAsked = false;
      await serve(page, {
        reader: ana,
        contacts: [
          contact("b1", "Bia Teste", waitsBefore ? request("p1", { can_answer: false, can_cancel: true }) : undefined),
          contact("b2", "Leo Teste"),
        ],
        special: (path, method) => {
          if (method === "POST" && path.endsWith("/ownership-requests")) {
            isAsked = true;
            return { status: 201, json: { data: { id: "p2" } } };
          }
          return isAsked && path === `contacts/${uuid("b2")}` ? { status: 500, json: {} } : undefined;
        },
      });
      await page.goto("/clientes");
      await toContact(page, "Bia Teste");
      await toList(page);
      await toContact(page, "Leo Teste");
      await attendance(page).getByRole("button", { name: "Pedir mudança" }).click();
      await page.getByRole("dialog").getByRole("button", { name: "Enviar pedido" }).click();
      await expect(page.getByRole("dialog")).toHaveCount(0, { timeout: 20_000 });
      await expect.poll(() => focused(page)).toBe("h2: Atendimento");
    });
  }

  for (const inOther of [false, true]) {
    test(`participante-{id}: added, but reading again fails, ${inOther ? "with the same person in another deal" : "control"}`, async ({ page }) => {
      let isAdded = false;
      await serve(page, {
        special: (path, method) => {
          if (path !== `deals/${uuid("d2")}`) return undefined;
          if (method === "PATCH") {
            isAdded = true;
            return { json: { data: { id: uuid("d2"), version: 2, stage_id: stages[1]?.id } } };
          }
          return isAdded ? { status: 500, json: {} } : undefined;
        },
      });
      await page.goto("/negocios");
      const add = page.getByRole("button", { name: "Adicionar participante" }).filter({ visible: true });
      if (inOther) {
        await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).click();
        await expect(add).toBeVisible();
        await page.goBack();
        await expect(title(page, "Negócios")).toBeVisible();
      }
      await page.getByRole("link", { name: "Leo Teste" }).filter({ visible: true }).click();
      await add.click();
      const sheet = page.getByRole("dialog", { name: "Adicionar participante" });
      await sheet.getByRole("searchbox").fill("Bia");
      await sheet.getByRole("button", { name: /Bia Teste/ }).click();
      await sheet.getByRole("radio", { name: "Outro comprador" }).click();
      await sheet.locator("button[type=submit]").click();
      await expect(page.locator("[data-slot=sheet-title]")).toHaveCount(0, { timeout: 20_000 });
      await expect.poll(() => focused(page)).toMatch(/^h2: /);
    });
  }

  for (const fromList of [false, true]) {
    test(`pedido-{id}: the request ended while it was contested, ${fromList ? "coming from the list of requests" : "control"}`, async ({ page }) => {
      let isOver = false;
      await serve(page, {
        special: (path, method, query) => {
          if (method === "POST" && path.endsWith("/contest")) {
            isOver = true;
            return { status: 204 };
          }
          if (path !== "erasure-requests") return undefined;
          const now = isOver ? { ...erasure, status: "cancelled" as const, can_contest: false } : erasure;
          const asked = query.get("status");
          const data = !asked || asked === now.status ? [now] : [];
          return { json: { data, meta: { page: 1, per_page: 20, total: data.length } } };
        },
      });
      await page.goto(fromList ? "/clientes/apagamentos" : "/clientes");
      await toContact(page, "Bia Teste");
      await page.getByRole("button", { name: "Contestar" }).filter({ visible: true }).click();
      const sheet = page.getByRole("dialog", { name: "Contestar o pedido" });
      await sheet.getByRole("textbox").fill("Ainda atendo.");
      await sheet.getByRole("button", { name: "Enviar contestação" }).click();
      await expect(sheet).toHaveCount(0);
      await expect.poll(() => focused(page)).toBe("h1: Bia Teste");
    });
  }

  test("aviso-do-pedido: a question that closes by itself lands on its own alert, not on the one of another customer", async ({ page }) => {
    let isGone = false;
    const leo = contact("b2", "Leo Teste", request("p2"));
    await serve(page, {
      contacts: [contact("b1", "Bia Teste", request("p1")), leo],
      special: (path) => {
        if (path.endsWith("/refuse")) return { status: 409, json: { error: { code: "conflict", field: null, message: "Mudou" } } };
        if (path === `contacts/${leo.id}` && isGone) return { json: { data: contact("b2", "Leo Teste") } };
        return undefined;
      },
    });
    await page.goto("/clientes");
    await toContact(page, "Bia Teste");
    await attendance(page).getByRole("button", { name: "Recusar" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Recusar pedido" }).click();
    await expect(page.getByText("O cliente mudou. Confira e tente de novo.")).toBeVisible();
    await toList(page);
    await toContact(page, "Leo Teste");
    await attendance(page).getByRole("button", { name: "Recusar" }).click();
    await expect(page.getByRole("alertdialog")).toBeVisible();
    isGone = true;
    await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    await expect.poll(() => copies(page, "aviso-do-pedido")).toEqual([true, false]);
    await expect.poll(() => focused(page)).toBe("div: Este pedido não vale mais.");
  });
});

test.describe("getElementById asks whether the form is still here", () => {
  const kept = "Nada foi pedido: um negócio fechado guarda estes dados.";
  const refused = "Este cliente já tem um pedido aberto.";
  const refusal = { status: 409, json: { error: { code: "refused", field: null, message: refused } } };
  const retained = { json: { data: { closed_on: "2026-12-01", allowed_on: "2031-12-01" } } };

  const sent = { json: { data: { id: "novo" } } };

  // Leaves the record while the request is on its way; `release` lets the answer arrive.
  async function askAndHold(page: Page, reply: Reply) {
    let release = () => {};
    const asked: string[] = [];
    const sending = new Promise<void>((resolve) => (release = resolve));
    await serve(page, {
      reader: ana,
      special: async (path, method) => {
        if (path.endsWith("/anonymize")) {
          const preview: Schemas["AnonymizationPreviewDto"] = { ...nothingElse, contest_until: "2099-01-03" };
          return { json: { data: preview } };
        }
        if (method !== "POST" || !path.endsWith("/erasure-requests")) return undefined;
        asked.push(path);
        await sending;
        return reply;
      },
    });
    await page.goto("/clientes");
    await toContact(page, "Bia Teste");
    await page.getByRole("button", { name: "Pedir para apagar" }).click();
    const sheet = page.getByRole("dialog", { name: "Pedir para apagar dados" });
    await sheet.getByLabel("Motivo").fill("A pessoa pediu.");
    await sheet.getByLabel("Senha atual", { exact: true }).fill("senha inventada");
    await sheet.getByRole("button", { name: "Enviar pedido" }).click();
    await expect(sheet.getByRole("button", { name: /^Enviando/ })).toBeVisible();
    return { sheet, release, asked };
  }

  // The term read for the form is dropped right after the page is left: later than this, the person comes back to the same form.
  const dropLate = (page: Page) =>
    page.addInitScript(() => {
      const real = window.setTimeout.bind(window);
      const late = (run: TimerHandler, wait?: number, ...rest: unknown[]) =>
        real(run, String(run).includes("optionalRemove") ? 60_000 : wait, ...rest);
      window.setTimeout = late as typeof window.setTimeout;
    });

  for (const { leaves, reply, says } of [
    { leaves: "discards the sheet", reply: retained, says: kept },
    { leaves: "goes back to the list", reply: retained, says: kept },
    { leaves: "goes back to the list", reply: refusal, says: refused },
    { leaves: "goes back to the list", reply: sent, says: "Pedido enviado. Nada foi apagado ainda." },
  ]) {
    test(`ask-erasure: the person ${leaves} while it is sent, and reads "${says}"`, async ({ page }) => {
      const { sheet, release } = await askAndHold(page, reply);
      if (leaves === "discards the sheet") {
        await page.keyboard.press("Escape");
        await page.getByRole("button", { name: "Descartar" }).click();
        // By role, the sheet is already gone while it still slides out.
        await expect(page.locator("[data-slot=sheet-title]")).toHaveCount(0);
      } else {
        await page.goBack();
        await expect(title(page, "Clientes")).toBeVisible();
      }
      release();
      const notice = page.locator("[data-sonner-toast]");
      await expect(notice).toContainText(says);
      await expect(notice).not.toContainText("Bia");
      if (says === kept) {
        await expect(notice).toContainText("“Pedir para apagar dados” não foi feito. A resposta chegou depois que você fechou ou saiu da página.");
      }
      if (leaves === "discards the sheet") return;
      await page.goForward();
      await expect(page).toHaveURL(new RegExp(uuid("b1")));
      if (says.startsWith("Pedido enviado")) {
        await expect(title(page, "Bia Teste")).toBeVisible();
        await expect(sheet).toHaveCount(0);
      } else if (says === kept) {
        await expect(sheet.getByRole("heading", { name: "Nada foi pedido" })).toBeVisible();
      } else {
        await expect(sheet.getByText(says)).toBeVisible();
        await expect(sheet.getByLabel("Motivo")).toHaveValue("A pessoa pediu.");
        await expect(sheet.getByLabel("Senha atual", { exact: true })).toHaveValue("");
      }
    });
  }

  for (const isLate of [false, true]) {
    const when = isLate ? ", before the form is dropped" : "";
    for (const { answers, reply } of [
      { answers: "sent", reply: sent },
      { answers: "retained", reply: retained },
      { answers: "refused", reply: refusal },
    ]) {
      test(`ask-erasure: the person leaves, comes back${when}, and only then the answer arrives: ${answers}`, async ({ page }) => {
        if (isLate) await dropLate(page);
        const { sheet, release, asked } = await askAndHold(page, reply);
        await page.goBack();
        await expect(title(page, "Clientes")).toBeVisible();
        await page.goForward();
        await expect(sheet.getByLabel("Motivo")).toHaveValue("A pessoa pediu.");
        await expect(sheet.getByLabel("Senha atual", { exact: true })).toHaveValue("");
        await expect(sheet.getByRole("button", { name: /^Enviando/ })).toHaveAttribute("aria-disabled", "true");
        await sheet.getByLabel("Senha atual", { exact: true }).press("Enter");
        release();
        const notice = page.locator("[data-sonner-toast]");
        if (answers === "sent") {
          await expect(notice).toContainText("Pedido enviado. Nada foi apagado ainda.");
          await expect(sheet).toHaveCount(0);
        } else if (answers === "retained") {
          await expect(sheet.getByRole("heading", { name: "Nada foi pedido" })).toBeFocused();
          await expect(sheet.getByRole("button", { name: "Enviar pedido" })).toHaveCount(0);
          await expect(notice).toHaveCount(0);
        } else {
          await expect(sheet.getByText(refused)).toBeVisible();
          await expect(sheet.getByRole("button", { name: "Enviar pedido" })).toBeVisible();
        }
        expect(asked).toEqual([`contacts/${uuid("b1")}/erasure-requests`]);
      });

      test(`ask-erasure: the answer of a customer${when} leaves alone the sheet of another one: ${answers}`, async ({ page }) => {
        if (isLate) await dropLate(page);
        const { sheet, release, asked } = await askAndHold(page, reply);
        await page.goBack();
        await expect(title(page, "Clientes")).toBeVisible();
        await toContact(page, "Leo Teste");
        await page.getByRole("button", { name: "Pedir para apagar" }).filter({ visible: true }).click();
        const reason = sheet.getByLabel("Motivo");
        await expect(reason).toHaveValue("");
        await reason.fill("O motivo do outro.");
        release();
        const says = { sent: "Pedido enviado. Nada foi apagado ainda.", retained: kept, refused }[answers];
        await expect(page.locator("[data-sonner-toast]")).toContainText(says ?? "");
        await expect(reason).toHaveValue("O motivo do outro.");
        await expect(reason).toBeFocused();
        await expect(sheet.getByRole("button", { name: "Enviar pedido" })).toBeVisible();
        await expect(sheet.getByRole("heading", { name: "Nada foi pedido" })).toHaveCount(0);
        await expect(sheet.getByRole("alert")).toHaveCount(0);
        expect(asked).toEqual([`contacts/${uuid("b1")}/erasure-requests`]);
      });
    }
  }

  test("ask-erasure: an answer that arrives after the sheet was discarded and opened again does not close the new one", async ({ page }) => {
    const { sheet, release } = await askAndHold(page, sent);
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Descartar" }).click();
    await expect(page.locator("[data-slot=sheet-title]")).toHaveCount(0);
    await page.getByRole("button", { name: "Pedir para apagar" }).click();
    await sheet.getByLabel("Motivo").fill("Outro motivo.");
    release();
    await expect(page.locator("[data-sonner-toast]")).toContainText("Pedido enviado. Nada foi apagado ainda.");
    await expect(sheet.getByLabel("Motivo")).toHaveValue("Outro motivo.");
  });

  const elsewhere = "É de um cliente que você abriu antes. Veja qual em “Abrir ficha”.";
  const outcomes = [
    { answers: "sent", reply: sent, says: "Pedido enviado. Nada foi apagado ainda." },
    { answers: "retained", reply: retained, says: kept },
    { answers: "refused", reply: refusal, says: refused },
  ];
  async function toAnother(page: Page) {
    await page.goBack();
    await expect(title(page, "Clientes")).toBeVisible();
    await toContact(page, "Leo Teste");
  }

  for (const { answers, reply, says } of outcomes) {
    test(`ask-erasure: with the sheet of another customer open, the notice says that it is about one opened before: ${answers}`, async ({ page }) => {
      const { sheet, release } = await askAndHold(page, reply);
      await toAnother(page);
      await page.getByRole("button", { name: "Pedir para apagar" }).filter({ visible: true }).click();
      const reason = sheet.getByLabel("Motivo");
      await reason.fill("O motivo do outro.");
      await page.clock.install();
      release();
      const notice = page.locator("[data-sonner-toast]");
      await expect(notice).toContainText(says);
      await expect(notice).toContainText(elsewhere);
      await expect(notice).not.toContainText(/Bia|Leo/);
      await expect(reason).toHaveValue("O motivo do outro.");
      await expect(sheet.getByRole("alert")).toHaveCount(0);
      await page.clock.runFor(60_000);
      await expect(notice).toHaveCount(1);
      await notice.getByText("Fechar", { exact: true }).click();
      await page.clock.runFor(1_000);
      await expect(notice).toHaveCount(0);
      await expect(reason).toHaveValue("O motivo do outro.");
    });

    for (const width of [320, 360]) {
      test(`ask-erasure: Abrir ficha opens the customer of the answer, at ${width} px: ${answers}`, async ({ page }) => {
        await page.setViewportSize({ width, height: 800 });
        const { release } = await askAndHold(page, reply);
        await toAnother(page);
        release();
        const notice = page.locator("[data-sonner-toast]");
        await expect(notice).toContainText(elsewhere);
        expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
        const button = notice.getByText("Abrir ficha", { exact: true });
        for (const part of [notice, button, notice.getByText("Fechar", { exact: true })]) {
          // Not 1: WebKit rounds a whole button to 0.9998.
          await expect(part).toBeInViewport({ ratio: 0.999 });
        }
        expect(await notice.evaluate((element) => element.scrollWidth <= element.clientWidth)).toBe(true);
        await button.click();
        await expect(page).toHaveURL(new RegExp(`/clientes/${uuid("b1")}$`));
        await expect(page.locator("h1").filter({ visible: true })).toHaveText("Bia Teste");
        await expect(notice).toHaveCount(0);
      });
    }

    test(`ask-erasure: the notice is still true back on the record without its button: ${answers}`, async ({ page }) => {
      const { release } = await askAndHold(page, reply);
      await toAnother(page);
      await page.clock.install();
      release();
      const notice = page.locator("[data-sonner-toast]");
      await expect(notice).toContainText(elsewhere);
      await page.goBack();
      await expect(title(page, "Clientes")).toBeVisible();
      await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).first().click();
      await expect(page.locator("h1").filter({ visible: true })).toHaveText("Bia Teste");
      await expect(notice).toContainText(says);
      await expect(notice).toContainText(elsewhere);
      await expect(notice).not.toContainText("na tela");
      await notice.getByText("Abrir ficha", { exact: true }).click();
      await page.clock.runFor(1_000);
      await expect(notice).toHaveCount(0);
      await expect(page).toHaveURL(new RegExp(`/clientes/${uuid("b1")}$`));
    });

    test(`ask-erasure: on the record itself, the notice stays as it was: ${answers}`, async ({ page }) => {
      const { release } = await askAndHold(page, reply);
      await page.keyboard.press("Escape");
      await page.getByRole("button", { name: "Descartar" }).click();
      await expect(page.locator("[data-slot=sheet-title]")).toHaveCount(0);
      release();
      const notice = page.locator("[data-sonner-toast]");
      await expect(notice).toContainText(says);
      await expect(notice).not.toContainText(elsewhere);
      await expect(notice).not.toContainText("Abrir ficha");
    });
  }

  for (const { now, reply, heading } of [
    { now: "removed", reply: { status: 404, json: { error: { code: "not_found", field: null, message: "Não existe" } } }, heading: "Não encontramos este cliente" },
    {
      now: "anonymized",
      reply: { json: { data: { id: uuid("b1"), version: 4, name: "Pessoa removida", anonymized_on: "2026-12-24" } } },
      heading: "Pessoa removida",
    },
  ]) {
    test(`ask-erasure: Abrir ficha of a customer already ${now} shows the page of that case`, async ({ page }) => {
      const { release } = await askAndHold(page, refusal);
      await toAnother(page);
      await page.route(`**/api/contacts/${uuid("b1")}`, (route) => route.fulfill(reply));
      release();
      await page.locator("[data-sonner-toast]").getByText("Abrir ficha", { exact: true }).click();
      await expect(page.locator("h1").filter({ visible: true })).toHaveText(heading);
      await expect(page.getByText("Bia Teste").filter({ visible: true })).toHaveCount(0);
    });
  }
});

test.describe("the sheets are outside the pages, in the order they were opened", () => {
  for (const leftOpen of [false, true]) {
    test(`sheet-title: Tentar novamente in Mover, ${leftOpen ? "with a sheet left open in a hidden deal" : "control"}`, async ({ page }) => {
      let isFailing = true;
      await serve(page, {
        special: (path) => (path === "stages" && isFailing ? { status: 404, json: {} } : undefined),
      });
      await page.goto("/negocios");
      await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).click();
      const add = page.getByRole("button", { name: "Adicionar participante" });
      await expect(add).toBeVisible();
      if (leftOpen) {
        await add.click();
        await expect(page.getByRole("dialog", { name: "Adicionar participante" })).toBeVisible();
      }
      await page.goBack();
      await expect(title(page, "Negócios")).toBeVisible();
      await page.getByRole("button", { name: "Mover negócio de Leo Teste" }).click();
      const sheet = page.getByRole("dialog").filter({ visible: true });
      const retry = sheet.getByRole("button", { name: "Tentar novamente" });
      await expect(retry).toBeVisible();
      isFailing = false;
      await retry.click();
      await expect(retry).toHaveCount(0);
      await expect.poll(() => focused(page)).toBe("h2: Mover negócio de Leo Teste");
    });
  }

  for (const leftOpen of [false, true]) {
    test(`origens-diferentes: Tentar novamente in Unir cadastros, ${leftOpen ? "with the same sheet left open in another customer" : "control"}`, async ({ page }) => {
      let isFailing = true;
      const leo = contact("b2", "Leo Teste");
      if (leo.origin) leo.origin.owner_id = davi.id;
      await serve(page, {
        reader: ana,
        contacts: [contact("b1", "Bia Teste"), leo],
        special: (path) => {
          if (path === "members" && isFailing) return { status: 404, json: {} };
          return path.endsWith("/merge-comparison") ? { json: { data: { different: [] } } } : undefined;
        },
      });
      const text = "Estes cadastros têm origens diferentes e não podem ser unidos.";
      const compare = async (name: string, other: string) => {
        await toContact(page, name);
        await page.getByRole("button", { name: "Unir com outro cadastro" }).filter({ visible: true }).click();
        const sheet = page.getByRole("dialog").filter({ visible: true });
        await sheet.getByRole("searchbox").fill(other);
        await sheet.getByRole("button", { name: new RegExp(other) }).click();
        await expect(sheet.getByRole("heading", { name: text })).toBeVisible();
        return sheet;
      };
      await page.goto("/clientes");
      if (leftOpen) {
        await compare("Bia Teste", "Leo Teste");
        await page.goBack();
        await expect(title(page, "Clientes")).toBeVisible();
      }
      const sheet = await compare("Leo Teste", "Bia Teste");
      // The sheet left behind went back to its first step.
      await expect.poll(() => copies(page, "origens-diferentes")).toEqual([true]);
      await expect(page.locator("[role=dialog]")).toHaveCount(leftOpen ? 2 : 1);
      const retry = sheet.getByRole("button", { name: "Tentar novamente" });
      isFailing = false;
      await retry.click();
      await expect(retry).toHaveCount(0);
      await expect.poll(() => focused(page)).toBe(`h3: ${text.slice(0, 60)}`);
    });
  }
});

test.describe("a record that the API does not give any more on the way back", () => {
  const editing = (page: Page) => page.getByRole("dialog").filter({ visible: true });
  const lost = (page: Page) => page.getByText("O que você digitou não foi salvo.");
  const refusals = {
    403: { code: "forbidden", heading: "Acesso não permitido" },
    404: { code: "not_found", heading: "Não encontramos este cliente" },
  };
  async function serveRefusing(page: Page, path: string, status: 403 | 404) {
    let isRefused = false;
    const json = { error: { code: refusals[status].code, field: null, message: "x" } };
    const other = Promise.withResolvers<void>();
    await serve(page, {
      special: async (asked) => {
        if (!isRefused) return;
        if (asked === path) return { status, json };
        if (asked === `contacts/${uuid("b2")}`) await other.promise;
      },
    });
    return Object.assign(() => (isRefused = true), { answerTheOther: other.resolve });
  }
  async function edit(page: Page, name: string, text?: string) {
    await toContact(page, name);
    await page.getByRole("button", { name: "Editar Contato" }).filter({ visible: true }).click();
    if (text) await editing(page).getByLabel("Nome").fill(text);
    await page.goBack();
    await expect(title(page, "Clientes")).toBeVisible();
  }

  for (const [status, typedIn] of [[403, "Bia Teste"], [403, "Leo Teste"], [404, "Leo Teste"], [403, undefined]] as const) {
    test(`customer ${status}: nothing of it stays, and each page says only its own loss, with text in ${typedIn ?? "none"}`, async ({ page }) => {
      const refuse = await serveRefusing(page, `contacts/${uuid("b1")}`, status);
      const { heading } = refusals[status];
      await page.goto("/clientes");
      for (const name of ["Leo Teste", "Bia Teste"]) await edit(page, name, name === typedIn ? "Outro Nome" : undefined);
      refuse();
      await page.goForward();
      await expect(title(page, heading)).toBeFocused();
      await expect(editing(page)).toHaveCount(0);
      await expect(page.getByText("Bia Teste").filter({ visible: true })).toHaveCount(0);
      await expect(page).not.toHaveTitle(/Bia/);
      await expect(lost(page)).toHaveCount(typedIn === "Bia Teste" ? 1 : 0);
      if (typedIn === "Bia Teste") return;
      await page.getByRole("link", { name: "Ver clientes" }).click();
      await page.getByRole("link", { name: "Leo Teste", exact: true }).filter({ visible: true }).click();
      await expect(title(page, "Cliente")).toBeVisible();
      await page.waitForTimeout(200);
      await expect(page.locator("#contato").filter({ visible: true })).toHaveCount(0);
      await expect(page.getByText("Leo Teste").filter({ visible: true })).toHaveCount(0);
      await expect(editing(page)).toHaveCount(0);
      refuse.answerTheOther();
      await expect(title(page, "Leo Teste")).toBeVisible();
      await expect(page.locator("#contato").filter({ visible: true })).toHaveCount(1);
      await expect(lost(page)).toHaveCount(typedIn ? 1 : 0);
    });
  }

  test("customer: a page without text does not answer for the text of the one that comes after it", async ({ page }) => {
    const refuse = await serveRefusing(page, `contacts/${uuid("b2")}`, 403);
    await page.goto("/clientes");
    await edit(page, "Leo Teste", "Outro Nome");
    await page.goForward();
    await expect(editing(page)).toHaveCount(1);
    await page.evaluate((to) => {
      (window as unknown as { next: { router: { push: (url: string) => void } } }).next.router.push(to);
    }, `/clientes/${uuid("b1")}`);
    await expect(title(page, "Bia Teste")).toBeVisible();
    refuse();
    refuse.answerTheOther();
    await page.goBack();
    await expect(title(page, "Acesso não permitido")).toBeFocused();
    await expect(lost(page)).toHaveCount(1);
    await page.goForward();
    await expect(page.locator("#contato").filter({ visible: true })).toHaveCount(1);
    await expect(title(page, "Bia Teste")).toBeVisible();
    await expect(lost(page)).toHaveCount(1);
  });

  test("deal at 320px: the name, the actions and the sheet go, the loss is said once and the focus goes to the title", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 800 });
    let isRefused = false;
    const lossStages = [...stages, { id: uuid("f4"), kind: "lost" as const, name: "Perdido" }];
    await serve(page, {
      reader: ana,
      special: (path) => {
        if (path === "stages") return { json: { data: lossStages } };
        if (!isRefused || path !== `deals/${uuid("d1")}`) return;
        return { status: 403, json: { error: { code: "forbidden", field: null, message: "x" } } };
      },
    });
    await page.goto("/negocios");
    await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).click();
    await page.getByRole("button", { name: "Mover para" }).click();
    await editing(page).getByRole("radio", { name: "Perdido" }).click();
    await editing(page).getByRole("button", { name: "Mover", exact: true }).click();
    await editing(page).getByRole("radio", { name: "Outro" }).click();
    await editing(page).getByLabel("Conte o que aconteceu").fill("Desistiu da mudança");
    await page.goBack();
    await expect(title(page, "Negócios")).toBeVisible();
    isRefused = true;
    await page.goForward();
    await expect(title(page, "Acesso não permitido")).toBeFocused();
    await expect(editing(page)).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Mover para" })).toHaveCount(0);
    await expect(page.getByText("Bia Teste").filter({ visible: true })).toHaveCount(0);
    await expect(page).not.toHaveTitle(/Bia/);
    await expect(lost(page)).toHaveCount(1);
    await expect(page.getByRole("link", { name: "Ver negócios" })).toBeVisible();
  });
});

test.describe("what was typed is there after more minutes than the cache keeps", () => {
  const away = 6 * 60_000;
  const typed = "Texto digitado";
  const sheet = (page: Page) => page.getByRole("dialog").filter({ visible: true });
  const press = (page: Page, name: string | RegExp) =>
    page.getByRole("button", { name, exact: typeof name === "string" }).filter({ visible: true }).first().click();
  const followUp: Schemas["FollowUpDto"] = {
    id: uuid("a1"),
    action: "Ligar amanhã",
    contact: { id: uuid("b1"), name: "Bia Teste" },
    deal: null,
    assignee: { id: caio.id, name: caio.name },
    due_on: "2026-12-30",
    due_time: null,
    completed_at: null,
    result: null,
    possible_duplicate: false,
  } as Schemas["FollowUpDto"];
  const lead = { id: uuid("a2"), version: 1, intent: "buy", source: "site", received_at: "2026-12-20T15:00:00Z", contact_id: uuid("b1") };
  const registered = {
    id: uuid("a3"),
    type: "record",
    version: 1,
    kind: "call",
    text: "Texto antigo",
    occurred_at: "2026-12-20T15:00:00Z",
    author: caio.name,
    can_edit: true,
  };
  const special: Special = (path, method) => {
    if (method !== "GET") return;
    if (path.endsWith("/timeline")) return { json: { data: [registered], meta: { page: 1, per_page: 20, total: 1 } } };
    if (path.endsWith("/checklist")) return { json: { data: [{ id: uuid("a4"), version: 1, done: false, text: "Pedir certidão" }] } };
    if (path === "follow-ups") return { json: { data: [followUp], meta: { page: 1, per_page: 20, total: 1 } } };
    if (path === `deals/${uuid("d1")}`) return { json: { data: { ...deal("d1", "Bia Teste"), leads: [lead] } } };
  };
  type Panel = { list: string; name: string | RegExp; field: string | RegExp };
  const panels: Panel[] = [
    { list: "/clientes", name: "Registrar contato", field: /^Detalhes/ },
    { list: "/clientes", name: "Novo follow-up", field: "O que fazer?" },
    { list: "/clientes", name: "Concluir: Ligar amanhã", field: "Como foi? (opcional)" },
    { list: "/clientes", name: "Editar: Ligar amanhã", field: "O que fazer?" },
    { list: "/clientes", name: "Editar Contato", field: "Nome" },
    { list: "/clientes", name: "Editar Documentos pessoais", field: /^Órgão emissor/ },
    { list: "/clientes", name: "Editar Sobre a pessoa", field: "Profissão (opcional)" },
    { list: "/clientes", name: "Editar Endereço", field: /^Bairro/ },
    { list: "/clientes", name: "Editar Perfil e origem", field: "Anotações (opcional)" },
    { list: "/clientes", name: /^Editar ?: Ligação/, field: /^Detalhes/ },
    { list: "/negocios", name: /^Editar ?: Ligação/, field: /^Detalhes/ },
    { list: "/negocios", name: "Editar Pedir certidão", field: "Texto do item" },
    { list: "/negocios", name: "Novo follow-up", field: "O que fazer?" },
    { list: "/negocios", name: "Concluir: Ligar amanhã", field: "Como foi? (opcional)" },
    { list: "/negocios", name: "Editar Imóvel e valores", field: "Título do imóvel (opcional)" },
    { list: "/negocios", name: /^Editar interesse|^Editar .*interesse/i, field: "Campanha (opcional)" },
    { list: "/negocios", name: /^Adicionar descrição/, field: "Descrição" },
    { list: "/negocios", name: /omentar/, field: "Escreva um comentário" },
  ];
  for (const { list, name, field } of panels) {
    test(`${list}: ${name}`, async ({ page }) => {
      await page.clock.install();
      await serve(page, { special });
      await page.goto(list);
      await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).first().click();
      await expect(title(page, "Bia Teste")).toBeVisible();
      await press(page, name);
      const box = page.getByRole("textbox", { name: field, exact: typeof field === "string" }).filter({ visible: true }).first();
      await box.fill(typed);
      await page.goBack();
      await expect(page).toHaveURL(new RegExp(`${list}$`));
      await page.clock.runFor(away);
      await page.goForward();
      await expect(box).toHaveValue(typed);
      await page.clock.runFor(1_000);
      await expect(box).toHaveValue(typed);
      if ((await sheet(page).count()) === 0) return;
      // Twice: a key pressed on coming back erases nothing.
      for (const visit of [1, 2]) {
        await expect(sheet(page).getByRole("heading", { level: 2 }), `visit ${visit}`).toBeFocused();
        await page.keyboard.press("x");
        await expect(box).toHaveValue(typed);
        await expect(sheet(page).locator("[aria-invalid=true]")).toHaveCount(0);
        if (visit === 2) return;
        await page.goBack();
        await expect(page).toHaveURL(new RegExp(`${list}$`));
        await page.goForward();
      }
    });
  }

  // The cursor stays in the field: hiding the page takes it away, and a blur then must not save the field as empty.
  for (const { list, name, field, text, shown } of [
    { list: "/clientes", name: "Editar Contato", field: "Nome", text: "Bia Digitada", shown: "Bia Digitada" },
    { list: "/negocios", name: "Editar Imóvel e valores", field: "Valor em reais (opcional)", text: "400000", shown: /^400\.?000(,00)?$/ },
    { list: "/negocios", name: "Novo follow-up", field: "O que fazer?", text: "Ligar", shown: "Ligar" },
  ]) {
    for (const waitsFor of [0, 1_000]) {
      test(`${name}: left with the cursor in the field, ${waitsFor} ms away`, async ({ page }) => {
        await page.clock.install();
        await serve(page, { special });
        await page.goto(list);
        await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).first().click();
        await press(page, name);
        const box = sheet(page).getByLabel(field, { exact: true });
        await box.click();
        await page.keyboard.press("ControlOrMeta+a");
        await page.keyboard.type(text);
        await expect(box).toBeFocused();
        // Twice: the second time the page was already hidden and shown once.
        for (const visit of [1, 2]) {
          await page.goBack();
          await expect(page).toHaveURL(new RegExp(`${list}$`));
          await page.clock.runFor(waitsFor);
          await page.goForward();
          await expect(box, `visit ${visit}`).toHaveValue(shown);
          await expect(sheet(page).locator("[aria-invalid=true]")).toHaveCount(0);
          await box.focus();
        }
      });
    }
  }

  async function openPanel(page: Page, name = "Editar Contato", field: string | RegExp = "Nome") {
    await page.goto("/clientes");
    await toContact(page, "Bia Teste");
    await press(page, name);
    const box = sheet(page).getByLabel(field, { exact: true });
    await box.fill(typed);
    return box;
  }
  async function leave(page: Page) {
    await page.goBack();
    await expect(title(page, "Clientes")).toBeVisible();
  }

  test("the question to discard is still there, and staying gives the focus back to the sheet", async ({ page }) => {
    await serve(page, { special });
    const box = await openPanel(page);
    await page.keyboard.press("Escape");
    const question = page.getByRole("alertdialog").filter({ visible: true });
    await expect(question).toBeVisible();
    await leave(page);
    await expect(question).toHaveCount(0);
    await page.goForward();
    await expect(question).toBeVisible();
    await expect(question.locator(":focus")).toHaveCount(1);
    await question.getByRole("button", { name: "Continuar editando" }).click();
    await expect(question).toHaveCount(0);
    await expect(sheet(page).getByRole("heading", { level: 2 })).toBeFocused();
    await expect(box).toHaveValue(typed);
    await page.keyboard.press("Escape");
    await question.getByRole("button", { name: "Descartar" }).click();
    await expect(sheet(page)).toHaveCount(0);
  });

  test("an open sheet of a page left behind does not hold the page on screen, also with two of them", async ({ page }) => {
    await serve(page, { special });
    await openPanel(page);
    await leave(page);
    for (const name of ["Leo Teste", undefined]) {
      await expect(sheet(page)).toHaveCount(0);
      const list = page.getByRole("main").filter({ visible: true });
      await expect(list).toHaveCount(1);
      expect(await list.evaluate((main) => Boolean(main.closest("[inert], [aria-hidden=true]")))).toBe(false);
      const link = list.getByRole("link").first();
      await link.focus();
      await expect(link).toBeFocused();
      await page.keyboard.press("Tab");
      await expect(page.locator(":focus").filter({ visible: true })).toHaveCount(1);
      await page.keyboard.press("Escape");
      await expect(page.getByRole("alertdialog").filter({ visible: true })).toHaveCount(0);
      if (!name) return;
      await toContact(page, name);
      await press(page, "Editar Contato");
      await sheet(page).getByLabel("Nome", { exact: true }).fill("Outro texto");
      await leave(page);
    }
  });

  test("a revealed number is masked again", async ({ page }) => {
    const saved = { type: "cpf", ending: "25" };
    await serve(page, {
      contacts: [{ ...contact("b1", "Bia Teste"), document: saved } as Schemas["ContactDto"], contact("b2", "Leo Teste")],
      special: (path) => (path.includes("/reveal") || path.endsWith("/revealed") ? { json: { data: { value: "52998224725" } } } : undefined),
    });
    await page.goto("/clientes");
    await toContact(page, "Bia Teste");
    await press(page, /^Mostrar CPF/);
    await expect(page.getByText("529.982.247-25")).toBeVisible();
    await leave(page);
    // The value left the memory at once. The text goes when React draws the hidden page again.
    await expect.poll(() => page.content(), { timeout: 2_000 }).not.toContain("529.982.247-25");
    await page.goForward();
    await expect(page.getByRole("button", { name: /^Mostrar CPF/ })).toBeVisible();
    await expect(page.getByText("529.982.247-25")).toHaveCount(0);
  });

  test("new terms are not a refusal: the data and the text stay", async ({ page }) => {
    let isOutdated = false;
    await serve(page, {
      special: (path, method) =>
        isOutdated && path === `contacts/${uuid("b1")}`
          ? { status: 403, json: { error: { code: "terms_outdated", field: null, message: "x" } } }
          : special(path, method, new URLSearchParams()),
    });
    const box = await openPanel(page);
    await leave(page);
    isOutdated = true;
    const refused = page.waitForResponse((answer) => answer.status() === 403);
    await page.goForward();
    await refused;
    await expect(box).toHaveValue(typed);
    isOutdated = false;
    await page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")));
    await expect(box).toHaveValue(typed);
    await expect(page.locator("h1", { hasText: "Bia Teste" })).toBeAttached();
    await expect(page.getByText("O que você digitou não foi salvo.")).toHaveCount(0);
  });

  test("a version that changed meanwhile is refused, with the text still there", async ({ page }) => {
    const sent: string[] = [];
    await page.clock.install();
    await serve(page, {
      special: (path, method, query) => {
        if (method !== "PATCH") return special(path, method, query);
        sent.push(path);
        return { status: 409, json: { error: { code: "conflict", field: null, message: "x" } } };
      },
    });
    const box = await openPanel(page);
    await leave(page);
    await page.clock.runFor(away);
    await page.goForward();
    await expect(box).toHaveValue(typed);
    await sheet(page).getByRole("button", { name: "Salvar" }).click();
    await expect(sheet(page).locator("[data-slot=save-failure]")).toBeFocused();
    await expect(box).toHaveValue(typed);
    expect(sent).toHaveLength(1);
  });

  // Answers `lose`: from then on the person does not see documents. A page that is shown again reads the person too, and that
  // answer may still arrive after the loss, with the access from before: `isTold` knows the ones that tell it.
  async function seeDocuments(page: Page) {
    let isAllowed = true;
    const telling = new Set<Sent>();
    const isTold = (response: Answer) => telling.has(response.request());
    await page.route("**/api/me", async (route) => {
      if (isAllowed) return route.fallback();
      telling.add(route.request());
      const workspace = { ...owner.workspace, name: "Imobiliária Exemplo", kind: "agency", role: caio.role, permissions: ["customer:read", "customer:write"] };
      const workspaces = [{ id: workspace.id, name: workspace.name, kind: "agency", role: caio.role }];
      return route.fulfill({ json: { data: { ...owner, workspaces, workspace } } });
    });
    const lose = async () => {
      isAllowed = false;
      const read = page.waitForResponse(isTold);
      await page.evaluate(() => window.dispatchEvent(new Event("focus")));
      await read;
    };
    return Object.assign(lose, { isTold });
  }
  const noAccess = "Você não tem mais acesso aos documentos.";
  const link = "https://exemplo.com/contrato";
  const holders = [
    { list: "/clientes", name: "Editar Documentos pessoais", field: /^Órgão emissor/, text: typed, isLost: true },
    { list: "/negocios", name: "Editar link do contrato", field: /^Link do contrato/, text: link, isLost: true },
    // Not of the documents: it stays in sight. Behind, everything of the customers leaves with any permission.
    { list: "/clientes", name: "Editar Contato", field: "Nome", text: typed, isLost: false },
  ];
  for (const how of ["with the page in sight", "on the way back"]) {
    for (const { list, name, field, text, isLost } of holders) {
      for (const isTyped of isLost ? [true, false] : [true]) {
        test(`documents are not seen any more ${how}: ${name}, ${isTyped ? "typed" : "untouched"}, ${isLost || how === "on the way back" ? "goes away" : "stays"}`, async ({ page }) => {
          if (how === "on the way back") await page.setViewportSize({ width: 320, height: 800 });
          await serve(page, { special });
          const lose = await seeDocuments(page);
          await page.goto(list);
          await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).first().click();
          await expect(title(page, "Bia Teste")).toBeVisible();
          await press(page, name);
          const box = sheet(page).getByLabel(field);
          await expect(box).toBeVisible();
          if (isTyped) await box.fill(text);
          // Whoever comes back before the tab acts on the new access finds the page as it was. The list tells that it did:
          // it is read when the person goes to it, and once more then. The focus reads it too, before the access is known:
          // only a reading that leaves after the answer about the person counts.
          let isKnown = false;
          const listIsRead = async (isReady = () => true) => {
            if (how !== "on the way back" || isLost) return;
            await page.waitForRequest((request) => isReady() && new URL(request.url()).pathname === "/api/contacts");
          };
          const arrived = listIsRead();
          if (how === "on the way back") {
            await page.goBack();
            await expect(page).toHaveURL(new RegExp(`${list}$`));
          }
          await arrived;
          page.on("response", (response) => {
            if (lose.isTold(response)) isKnown = true;
          });
          const acted = listIsRead(() => isKnown);
          await lose();
          await acted;
          if (how === "on the way back") await page.goForward();
          const notice = page.getByText(noAccess);
          if (isLost) {
            await expect(sheet(page)).toHaveCount(0);
            await expect(notice).toHaveText(isTyped ? `${noAccess} O que você digitou não foi salvo.` : noAccess);
            await expect(title(page, "Bia Teste")).toBeFocused();
          } else if (how === "on the way back") {
            await expect(page.getByText("O que você digitou não foi salvo.", { exact: true })).toBeVisible();
            await expect(sheet(page)).toHaveCount(0);
            await expect(title(page, "Bia Teste")).toBeFocused();
          } else await expect(box).toHaveValue(text);
          await expect(page.locator("#arquivos")).toHaveCount(0);
          if (!isLost) await expect(notice).toHaveCount(0);
        });
      }
    }
  }

  for (const list of ["/negocios", "/clientes"]) {
    for (const how of ["with the page in sight", "on the way back"]) {
      for (const isTyped of [true, false]) {
        test(`${list}: the files are not seen any more ${how}: the request to erase one, ${isTyped ? "typed" : "untouched"}, goes away`, async ({ page }) => {
          if (how === "on the way back") await page.setViewportSize({ width: 320, height: 800 });
          const file = {
            id: uuid("f9"),
            contact_id: uuid("b1"),
            file_name: "documento-teste.pdf",
            kind: "other",
            content_type: "application/pdf",
            size_bytes: 1000,
            created_at: "2026-12-20T15:00:00Z",
          };
          const kept = { status: 409, json: { error: { code: "refused", field: null, message: "Só quem enviou pode remover este arquivo." } } };
          const preview: Schemas["AnonymizationPreviewDto"] = { ...nothingElse, contest_until: "2099-01-03" };
          const term = { json: { data: preview } };
          await serve(page, {
            reader: ana,
            special: (path, method, query) => {
              if (path === "contact-documents") return { json: { data: [file] } };
              if (path === `contact-documents/${file.id}`) return kept;
              return path.endsWith("/anonymize") ? term : special(path, method, query);
            },
          });
          const lose = await seeDocuments(page);
          await page.goto(list);
          await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).first().click();
          await expect(title(page, "Bia Teste")).toBeVisible();
          await press(page, "Remover documento-teste.pdf");
          await page.getByRole("alertdialog").getByRole("button", { name: "Remover" }).click();
          await press(page, "Pedir para apagar um arquivo (Outro)");
          const box = sheet(page).getByLabel(/^Motivo/);
          await expect(box).toBeVisible();
          if (isTyped) await box.fill(typed);
          if (how === "on the way back") {
            await page.goBack();
            await expect(page).toHaveURL(new RegExp(`${list}$`));
          }
          await lose();
          if (how === "on the way back") await page.goForward();
          await expect(page.getByText(noAccess)).toHaveText(isTyped ? `${noAccess} O que você digitou não foi salvo.` : noAccess);
          await expect(sheet(page)).toHaveCount(0);
          await expect(title(page, "Bia Teste")).toBeFocused();
        });
      }
    }
  }

  test("documents are not seen any more after they were saved: nothing was lost", async ({ page }) => {
    await serve(page, { special });
    const lose = await seeDocuments(page);
    await openPanel(page, "Editar Documentos pessoais", /^Órgão emissor/);
    await sheet(page).getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Dados salvos.")).toBeVisible();
    await expect(sheet(page)).toHaveCount(0);
    await lose();
    await expect(page.locator("#arquivos")).toHaveCount(0);
    await page.waitForTimeout(300);
    await expect(page.getByText(/não foi salvo|não tem mais acesso/)).toHaveCount(0);
  });

  for (const width of [320, 1280]) {
    test(`Mover: the choice has the focus on the way back, at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await serve(page, { special });
      await page.goto("/clientes");
      // By the menu, as a person goes: it is only on the page once the router works, and a push before that is lost.
      await page.getByRole("link", { name: "Negócios", exact: true }).filter({ visible: true }).click();
      await page.getByRole("button", { name: /^Mover .*Bia Teste/ }).filter({ visible: true }).click();
      await sheet(page).getByRole("radio").last().click();
      await page.goBack();
      await expect(title(page, "Clientes")).toBeVisible();
      await page.goForward();
      await expect(sheet(page).getByRole("radio", { checked: true }).first()).toBeFocused();
    });
  }

  for (const [kind, path, list] of [["customer", `contacts/${uuid("b1")}`, "/clientes"], ["deal", `deals/${uuid("d1")}`, "/negocios"]] as const) {
    test(`${kind}, no network: the notice has no button`, async ({ page, context }) => {
      await serve(page);
      await page.goto(list);
      await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).first().click();
      await expect(title(page, "Bia Teste")).toBeVisible();
      await page.goBack();
      await expect(page).toHaveURL(new RegExp(`${list}$`));
      // The address changes a little before the page is hidden, and only a page that was hidden is read again.
      await expect(title(page, "Bia Teste")).toHaveCount(0);
      await context.setOffline(true);
      await page.goForward();
      const notice = page.getByRole("alert").filter({ hasText: "Sem conexão. Os dados são atualizados quando a internet voltar." });
      await expect(notice).toBeVisible();
      await expect(notice.getByRole("button")).toHaveCount(0);
      await expect(page.getByText("Não foi possível atualizar.")).toHaveCount(0);
      await context.setOffline(false);
      await expect(notice).toHaveCount(0);
    });

    test(`${kind}, no network and nothing kept any more: a notice says so, and the page arrives with the network`, async ({ page, context }) => {
      await page.clock.install();
      await serve(page);
      await page.goto(list);
      await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).first().click();
      await expect(title(page, "Bia Teste")).toBeVisible();
      await page.goBack();
      await expect(page).toHaveURL(new RegExp(`${list}$`));
      // The hour counts from when the page is hidden, a little after the address changes.
      await expect(title(page, "Bia Teste")).toHaveCount(0);
      await page.clock.runFor(61 * 60_000);
      await context.setOffline(true);
      await page.goForward();
      const notice = page.getByRole("alert").filter({ hasText: "Sem conexão." });
      await expect(notice).toBeVisible();
      await expect(title(page, "Bia Teste")).toHaveCount(0);
      await expect(page.locator("main [aria-busy=true]").filter({ visible: true }).first()).toBeVisible();
      await context.setOffline(false);
      await expect(title(page, "Bia Teste")).toBeVisible();
      await expect(notice).toHaveCount(0);
    });

    const panel = kind === "customer" ? { name: "Editar Contato", field: "Nome" } : { name: "Editar Imóvel e valores", field: "Título do imóvel (opcional)" };
    for (const failure of ["500", "no network"]) {
      test(`${kind}, ${failure} on the way back: the data and the text stay, a notice says so and trying again works, at 320px`, async ({ page, context }) => {
        await page.clock.install();
        await page.setViewportSize({ width: 320, height: 800 });
        let isFailing = false;
        await serve(page, {
          special: (asked, method, query) =>
            isFailing && asked === path
              ? { status: 500, json: { error: { code: "internal", field: null, message: "x" } } }
              : special(asked, method, query),
        });
        await page.goto(list);
        await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).first().click();
        await press(page, panel.name);
        const box = sheet(page).getByLabel(panel.field, { exact: true });
        await box.fill(typed);
        await page.goBack();
        await expect(page).toHaveURL(new RegExp(`${list}$`));
        await page.clock.runFor(away);
        if (failure === "500") isFailing = true;
        else await context.setOffline(true);
        await page.goForward();
        await page.clock.runFor(10_000);
        const notice = page.getByText(failure === "500" ? "Não foi possível atualizar." : "Sem conexão.").filter({ visible: true });
        await expect(notice).toHaveCount(1);
        await expect(box).toHaveValue(typed);
        await page.clock.resume();
        // Without network some blocks keep loading, and their animation never ends.
        await page.emulateMedia({ reducedMotion: "reduce" });
        await expectAccessible(page, 320);
        isFailing = false;
        await context.setOffline(false);
        await page.keyboard.press("Escape");
        await page.getByRole("button", { name: "Continuar editando" }).click();
        await expect(box).toHaveValue(typed);
        if (failure === "500") {
          await page.evaluate(() => [...document.querySelectorAll("button")].find((one) => one.checkVisibility() && one.textContent === "Tentar novamente")?.click());
        }
        await page.clock.runFor(1_000);
        await expect(notice).toHaveCount(0);
        await expect(box).toHaveValue(typed);
      });
    }
  }

  test("a new deal opened from a customer", async ({ page }) => {
    await page.clock.install();
    await serve(page, { special });
    await page.goto("/clientes");
    await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).first().click();
    await page.getByRole("link", { name: "Novo negócio" }).filter({ visible: true }).click();
    const box = sheet(page).getByLabel("Imóvel (opcional)", { exact: true });
    await box.fill(typed);
    await page.goBack();
    await expect(title(page, "Bia Teste")).toBeVisible();
    await page.clock.runFor(away);
    await page.goForward();
    await expect(box).toHaveValue(typed);
    await page.clock.runFor(1_000);
    await expect(box).toHaveValue(typed);
  });

  for (const reason of ["anonymized", "merged", "delivered"]) {
    test(`a customer ${reason} meanwhile: nothing of the page left behind shows before it is read again`, async ({ page }) => {
      let isErased = false;
      const answer = Promise.withResolvers<void>();
      await serve(page, {
        special: async (path) => {
          if (isErased && path === `contacts/${uuid("b2")}`) await answer.promise;
          return undefined;
        },
      });
      await page.goto("/clientes");
      await toContact(page, "Leo Teste");
      await press(page, "Editar Contato");
      await sheet(page).getByLabel("Nome", { exact: true }).fill(typed);
      await page.goBack();
      await expect(title(page, "Clientes")).toBeVisible();
      isErased = true;
      await page.evaluate(([id, reason]) => new BroadcastChannel("customer-erasure").postMessage({ id, reason }), [uuid("b2"), reason]);
      await page.waitForTimeout(500);
      await expect(title(page, "Clientes")).toBeVisible();
      await page.getByRole("link", { name: "Leo Teste" }).filter({ visible: true }).first().click();
      await expect(page).toHaveURL(new RegExp(uuid("b2")));
      await page.waitForTimeout(500);
      await expect(title(page, "Leo Teste")).toHaveCount(0);
      await expect(page.locator("#contato").filter({ visible: true })).toHaveCount(0);
      expect(await page.evaluate((typed) => [...document.querySelectorAll("input")].some(({ value }) => value === typed), typed)).toBe(false);
      answer.resolve();
      await expect(title(page, "Leo Teste")).toBeVisible();
      await expect(sheet(page)).toHaveCount(0);
    });
  }
});

for (const width of [320, 1280]) {
  test(`a sheet left open behind, and somebody left the agency from another tab: the next page says that the text is gone, at ${width}px`, async ({ page, context }) => {
    await page.setViewportSize({ width, height: 800 });
    await serve(page, {});
    await page.goto("/clientes");
    await toContact(page, "Leo Teste");
    await page.getByRole("button", { name: "Editar Contato", exact: true }).filter({ visible: true }).click();
    await page.getByRole("dialog").getByLabel("Nome", { exact: true }).fill("Texto digitado antes de sair");
    await page.goBack();
    await expect(title(page, "Clientes")).toBeVisible();
    const lost = page.locator("[data-sonner-toast]").filter({ hasText: "O que você digitou não foi salvo." });
    const other = await context.newPage();
    await serve(other, {});
    await other.goto("/clientes");
    await other.evaluate(() => new BroadcastChannel("customer-erasure").postMessage({ id: "", reason: "departed" }));
    await page.bringToFront();
    await page.waitForTimeout(500);
    await expect(lost).toHaveCount(0);
    await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).first().click();
    await expect(title(page, "Bia Teste")).toBeVisible();
    await expect(lost).toHaveCount(1);
    await expect(lost).toBeInViewport({ ratio: 1 });
    await expect(page.getByRole("dialog")).toHaveCount(0);
  });
}

test("text typed in the page itself, and Voltar after somebody left the agency: the browser does not ask, and the page before opens", async ({ page }) => {
  const asked: string[] = [];
  page.on("dialog", (dialog) => {
    asked.push(dialog.type());
    void dialog.dismiss();
  });
  await serve(page, { reader: ana });
  await page.goto("/negocios");
  await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).first().click();
  await page.getByRole("button", { name: "Adicionar descrição" }).click();
  await page.locator("[data-slot=description-form] textarea").pressSequentially("Texto digitado");
  await page.evaluate(() => new BroadcastChannel("customer-erasure").postMessage({ id: "", reason: "departed" }));
  await page.waitForTimeout(500);
  await expect(page.locator("[data-slot=description-form] textarea")).toHaveValue("Texto digitado");
  await page.goBack();
  await expect(title(page, "Negócios")).toBeVisible();
  expect(asked).toEqual([]);
});

test("anonymizing with the sheet of another customer left open behind says that its text is gone", async ({ page }) => {
  await serve(page, {
    reader: ana,
    contacts: [{ ...contact("b1", "Bia Teste"), origin: null }, contact("b2", "Leo Teste")],
    special: (path, method) => {
      if (!path.endsWith("/anonymize")) return undefined;
      const preview: Schemas["AnonymizationPreviewDto"] = { ...nothingElse, contest_until: "2099-01-03" };
      return method === "GET" ? { json: { data: preview } } : { status: 204 };
    },
  });
  await page.goto("/clientes");
  await toContact(page, "Leo Teste");
  await page.getByRole("button", { name: "Editar Contato", exact: true }).filter({ visible: true }).click();
  await page.getByRole("dialog").getByLabel("Nome", { exact: true }).fill("Texto digitado antes de sair");
  await page.goBack();
  await expect(title(page, "Clientes")).toBeVisible();
  await toContact(page, "Bia Teste");
  await page.getByRole("button", { name: "Anonimizar", exact: true }).filter({ visible: true }).click();
  const sheet = page.getByRole("dialog").filter({ visible: true });
  await sheet.getByLabel(/^Digite/).fill("Bia Teste");
  await sheet.getByRole("button", { name: "Anonimizar" }).click();
  await expect(page.locator("[data-sonner-toast]")).toContainText("Dados apagados. O que você digitou não foi salvo.");
  await expect(title(page, "Clientes")).toBeVisible();
});

test.describe("what confirms something that cannot be undone is not kept", () => {
  const sheetOf = (page: Page) => page.getByRole("dialog").filter({ visible: true });
  const press = (page: Page, name: string) => page.getByRole("button", { name, exact: true }).filter({ visible: true }).first().click();
  const pdf = { name: "pedido.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.4") };

  async function openBia(page: Page) {
    await page.goto("/clientes");
    await toContact(page, "Bia Teste");
  }
  async function leaveFor(page: Page, minutes: number) {
    await page.goBack();
    await expect(title(page, "Clientes")).toBeVisible();
    await page.clock.runFor(minutes * 60_000);
  }
  // `previews` answers, in turn, what is read of the request; the last one repeats.
  async function ask(page: Page, previews: (Reply | Promise<Reply>)[]) {
    const sent: string[] = [];
    await page.clock.install();
    await serve(page, {
      reader: ana,
      special: async (path, method) => {
        if (path.endsWith("/anonymize")) return previews.length > 1 ? previews.shift() : previews[0];
        if (method !== "POST" || !path.endsWith("/erasure-requests")) return undefined;
        sent.push(path);
        return { json: { data: { id: "novo" } } };
      },
    });
    await openBia(page);
    await press(page, "Pedir para apagar");
    const sheet = sheetOf(page);
    await sheet.getByLabel("Motivo").fill("A pessoa pediu.");
    await sheet.locator("input[type=file]").setInputFiles(pdf);
    await expect(sheet.getByText("pedido.pdf")).toBeVisible();
    await sheet.getByLabel("Senha atual", { exact: true }).fill("senha inventada");
    return { sheet, sent };
  }
  const term = (contest_until: string): Reply => {
    const preview: Schemas["AnonymizationPreviewDto"] = { ...nothingElse, contest_until };
    return { json: { data: preview } };
  };
  const send = (page: Page) => sheetOf(page).getByRole("button", { name: "Enviar pedido" });

  for (const minutes of [0, 6]) {
    test(`Pedir para apagar keeps only the reason, and waits for the new reading, ${minutes} minutes away`, async ({ page }) => {
      const again = Promise.withResolvers<Reply>();
      const { sheet, sent } = await ask(page, [term("2099-01-03"), again.promise]);
      await leaveFor(page, minutes);
      await page.goForward();
      await expect(sheet.getByLabel("Motivo")).toHaveValue("A pessoa pediu.");
      await expect(sheet.getByLabel("Senha atual", { exact: true })).toHaveValue("");
      await expect(sheet.getByText("pedido.pdf")).toHaveCount(0);
      await expect(sheet.locator("[aria-invalid=true]")).toHaveCount(0);
      await expect(sheet.getByRole("heading", { name: "Pedir para apagar dados" })).toBeFocused();
      await sheet.getByLabel("Senha atual", { exact: true }).fill("senha inventada");
      await expect(sheet.getByRole("button", { name: "Verificando…" })).toHaveAttribute("aria-disabled", "true");
      await page.keyboard.press("Enter");
      expect(sent).toHaveLength(0);
      again.resolve(term("2099-01-03"));
      await expect(send(page)).toBeVisible();
      await expect(sheet.getByText("Mudou o prazo ou o que será apagado.")).toHaveCount(0);
      await expect(sheet.getByLabel("Senha atual", { exact: true })).toHaveValue("senha inventada");
      expect(sent).toHaveLength(0);
      await send(page).click();
      await expect.poll(() => sent.length).toBe(1);
    });
  }

  test("Pedir para apagar says that the new reading changed, at 320px", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 800 });
    const { sheet, sent } = await ask(page, [term("2099-01-03"), term("2099-01-04")]);
    await leaveFor(page, 0);
    await page.goForward();
    await expect(sheet.getByText("Mudou o prazo ou o que será apagado. Confira antes de enviar.")).toBeInViewport();
    await expect(page.locator(":focus")).toContainText("Mudou o prazo ou o que será apagado.");
    await expect(sheet.getByText(/04\/01\/2099/)).toBeVisible();
    await expect(sheet.getByLabel("Motivo")).toHaveValue("A pessoa pediu.");
    expect(sent).toHaveLength(0);
  });

  test("Pedir para apagar does not send while the new reading fails", async ({ page }) => {
    const failure: Reply = { status: 500, json: { error: { code: "internal", field: null, message: "x" } } };
    const { sheet, sent } = await ask(page, [term("2099-01-03"), failure, failure, failure, failure, term("2099-01-03")]);
    await leaveFor(page, 0);
    await page.goForward();
    await page.clock.runFor(10_000);
    await expect(sheet.getByText("Não foi possível conferir o prazo deste pedido.")).toBeVisible();
    await expect(sheet.getByLabel("Motivo")).toHaveValue("A pessoa pediu.");
    await sheet.getByLabel("Senha atual", { exact: true }).fill("senha inventada");
    await send(page).click();
    await page.clock.runFor(10_000);
    await expect(sheet.getByText("Não foi possível conferir o prazo deste pedido.")).toHaveCount(0);
    await expect(send(page)).toBeVisible();
    expect(sent).toHaveLength(0);
    await send(page).click();
    await expect.poll(() => sent.length).toBe(1);
  });

  for (const [status, code] of [[403, "forbidden"], [404, "not_found"]] as const) {
    for (const how of ["on the way back", "with the page in sight"]) {
      test(`Pedir para apagar takes the form away when it is refused ${how}, ${status}`, async ({ page }) => {
        const { sheet } = await ask(page, [term("2099-01-03"), { status, json: { error: { code, field: null, message: "x" } } }]);
        if (how === "on the way back") {
          await leaveFor(page, 0);
          await page.goForward();
        } else await page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")));
        await expect(sheet.getByLabel("Motivo")).toHaveCount(0);
        await expect(sheet.getByRole("heading", { level: 3 })).toBeFocused();
        await expect(sheet.getByRole("button", { name: "Tentar novamente" })).toHaveCount(0);
        await expect(page.getByText("O que você digitou não foi salvo.")).toHaveCount(1);
        await expect(page.locator("h1", { hasText: "Bia Teste" })).toBeAttached();
      });
    }
  }

  test("Pedir para apagar says that there is no network, and sends after it is back", async ({ page, context }) => {
    const { sheet, sent } = await ask(page, [term("2099-01-03")]);
    await page.goBack();
    await expect(title(page, "Clientes")).toBeVisible();
    await context.setOffline(true);
    // Until the page knows, a reading would still go out, and the mocked API answers it without network too.
    await page.waitForFunction(() => !navigator.onLine);
    await page.goForward();
    const offline = sheet.getByText("Sem conexão. Dá para enviar quando a internet voltar.");
    await expect(offline).toBeVisible();
    await sheet.getByLabel("Senha atual", { exact: true }).fill("senha inventada");
    await send(page).click();
    await expect(offline).toBeVisible();
    expect(sent).toHaveLength(0);
    await context.setOffline(false);
    await expect(offline).toHaveCount(0);
    expect(sent).toHaveLength(0);
    await send(page).click();
    await expect.poll(() => sent.length).toBe(1);
  });

  test("Pedir para apagar forgets that the reading had changed when the page is left again", async ({ page }) => {
    const { sheet } = await ask(page, [term("2099-01-03"), term("2099-01-04")]);
    const changed = sheet.getByText("Mudou o prazo ou o que será apagado.");
    await leaveFor(page, 0);
    await page.goForward();
    await expect(changed).toBeVisible();
    await leaveFor(page, 0);
    await page.goForward();
    await expect(send(page)).toBeVisible();
    await expect(changed).toHaveCount(0);
    await expect(sheet.getByLabel("Motivo")).toHaveValue("A pessoa pediu.");
  });

  for (const minutes of [0, 6]) {
    test(`Anonimizar comes back empty, ${minutes} minutes away`, async ({ page }) => {
      await page.clock.install();
      await serve(page, {
        reader: ana,
        contacts: [{ ...contact("b1", "Bia Teste"), origin: null }, contact("b2", "Leo Teste")],
        special: (path) => (path.endsWith("/anonymize") ? term("2099-01-03") : undefined),
      });
      await openBia(page);
      await press(page, "Anonimizar");
      const name = sheetOf(page).getByLabel("Digite Bia Teste para confirmar");
      await name.fill("Bia Teste");
      await leaveFor(page, minutes);
      await page.goForward();
      await expect(name).toHaveValue("");
      await expect(name).not.toHaveAttribute("aria-invalid", "true");
    });

    test(`Unir comes back at the first step, with nothing typed or chosen, ${minutes} minutes away`, async ({ page }) => {
      await page.clock.install();
      await serve(page, {
        reader: ana,
        special: (path) => (path.endsWith("/merge-comparison") ? { json: { data: { different: [] } } } : undefined),
      });
      await openBia(page);
      await press(page, "Unir com outro cadastro");
      const sheet = sheetOf(page);
      const search = sheet.getByRole("searchbox");
      await search.fill("Leo");
      await leaveFor(page, minutes);
      await page.goForward();
      await expect(search).toHaveValue("");
      await search.fill("Leo Teste");
      await page.clock.runFor(1_000);
      await sheet.getByRole("button", { name: /Leo Teste/ }).click();
      await sheet.getByRole("radio", { name: "Leo Teste" }).click();
      await press(page, "Unir cadastros");
      await expect(page.getByRole("alertdialog")).toBeVisible();
      await leaveFor(page, minutes);
      await page.goForward();
      await expect(search).toHaveValue("");
      await expect(page.getByRole("alertdialog").filter({ visible: true })).toHaveCount(0);
      await expect(sheet.getByText("Escolhido:")).toHaveCount(0);
      await expect(sheet.getByRole("radio")).toHaveCount(0);
    });
  }

  test("the kind of the file to send stays, 6 minutes away", async ({ page }) => {
    await page.clock.install();
    await serve(page);
    await openBia(page);
    const kind = page.getByLabel("Tipo do documento").filter({ visible: true });
    await kind.selectOption({ index: 1 });
    const chosen = await kind.inputValue();
    expect(chosen).not.toBe("");
    await leaveFor(page, 6);
    await page.goForward();
    await expect(kind).toHaveValue(chosen);
    await page.clock.runFor(1_000);
    await expect(kind).toHaveValue(chosen);
  });
});

test.describe("a customer that this tab already knows to be gone does not come back", () => {
  const typed = "Texto digitado";
  const failure = { status: 500, json: { error: { code: "internal", field: null, message: "x" } } };
  const gone = { status: 404, json: { error: { code: "not_found", field: null, message: "x" } } };
  const never = new Promise<undefined>(() => {});
  const bia = `contacts/${uuid("b1")}`;
  const press = (page: Page, name: string) => page.getByRole("button", { name, exact: true }).filter({ visible: true }).first().click();
  const open = async (page: Page, name: string) => {
    await page.getByRole("link", { name }).filter({ visible: true }).first().click();
    await expect(title(page, name)).toBeVisible();
  };
  const goTo = async (page: Page, name: string) => {
    await page.getByRole("link", { name, exact: true }).filter({ visible: true }).first().click();
    await expect(title(page, name)).toBeVisible();
  };
  async function expectNothingOf(page: Page, name: string) {
    await expect(title(page, name)).toHaveCount(0);
    await expect(page.locator("#contato").filter({ visible: true })).toHaveCount(0);
    const isTyped = (text: string) => [...document.querySelectorAll("input")].some(({ value }) => value === text);
    expect(await page.evaluate(isTyped, typed)).toBe(false);
  }

  test("removed here, and back with no network", async ({ page, context }) => {
    let isRemoved = false;
    await serve(page, {
      special: (path, method) => {
        if (path === bia && isRemoved) return never;
        if (path !== bia || method !== "DELETE") return;
        isRemoved = true;
        return { json: { data: contact("b1", "Bia Teste") } };
      },
    });
    await page.goto("/clientes");
    await open(page, "Bia Teste");
    await goTo(page, "Negócios");
    await goTo(page, "Clientes");
    await open(page, "Bia Teste");
    await press(page, "Remover cliente");
    await press(page, "Remover");
    await expect(title(page, "Clientes")).toBeVisible();
    await context.setOffline(true);
    await page.evaluate(() => history.go(-3));
    await expect(page).toHaveURL(new RegExp(uuid("b1")));
    await page.waitForTimeout(500);
    await expectNothingOf(page, "Bia Teste");
  });

  test("handed over from here, and back with no network", async ({ page, context }) => {
    const accepted = Promise.withResolvers<void>();
    let isAccepted = false;
    await serve(page, {
      contacts: [contact("b1", "Bia Teste", request("pedido-1")), contact("b2", "Leo Teste")],
      special: async (path, method) => {
        if (path === bia && isAccepted) return never;
        if (method !== "POST" || path !== "ownership-requests/pedido-1/accept") return;
        await accepted.promise;
        isAccepted = true;
        return { status: 204 };
      },
    });
    await page.goto("/clientes");
    await open(page, "Bia Teste");
    await press(page, "Aceitar");
    await press(page, "Aceitar pedido");
    await goTo(page, "Clientes");
    accepted.resolve();
    await expect(page.locator("[data-sonner-toast]")).toHaveCount(1);
    await context.setOffline(true);
    await page.goBack();
    await expect(page).toHaveURL(new RegExp(uuid("b1")));
    await page.waitForTimeout(500);
    await expectNothingOf(page, "Bia Teste");
  });

  test("another page was told that the customer is gone, and this one fails to read", async ({ page }) => {
    let answer: Reply;
    const closed = { id: uuid("f3"), kind: "closed", name: "Fechado" };
    const special: Special = (path, method) => {
      if (path === "stages" && method === "GET") return { json: { data: [...stages, closed] } };
      if (path === bia && method === "GET") return answer;
      const missing = { deal: [], contacts: [{ contact_id: uuid("b1"), name: "Bia Teste", fields: ["document"] }] };
      if (path === `deals/${uuid("d1")}`) return { json: { data: { ...deal("d1", "Bia Teste"), missing } } };
    };
    await serve(page, { reader: ana, special });
    await page.goto("/clientes");
    await open(page, "Bia Teste");
    await press(page, "Editar Contato");
    await page.getByRole("dialog").getByLabel("Nome", { exact: true }).fill(typed);
    await page.goBack();
    await expect(title(page, "Clientes")).toBeVisible();
    await goTo(page, "Negócios");
    await open(page, "Bia Teste");
    const refused = page.waitForResponse((response) => response.url().endsWith(bia) && response.status() === 404);
    answer = gone;
    await press(page, "Fechar negócio");
    await refused;
    answer = failure;
    const failed = page.waitForResponse((response) => response.url().endsWith(bia) && response.status() === 500);
    await page.keyboard.press("Escape");
    await press(page, "Fechar negócio");
    await failed;
    await page.keyboard.press("Escape");
    await goTo(page, "Clientes");
    await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).first().click();
    await expect(page).toHaveURL(new RegExp(uuid("b1")));
    await page.waitForTimeout(500);
    await expectNothingOf(page, "Bia Teste");
  });

  test("a deal refused on the board: the list of customers shows nothing of before, with no network", async ({ page, context }) => {
    const closed = { id: uuid("f3"), kind: "closed", name: "Fechado" };
    const forbidden = { status: 403, json: { error: { code: "forbidden", field: null, message: "x" } } };
    let isOffline = false;
    await serve(page, {
      reader: ana,
      special: (path) => {
        if (path === "stages") return { json: { data: [...stages, closed] } };
        if (path === `deals/${uuid("d1")}`) return forbidden;
        if (isOffline) return never;
      },
    });
    await page.goto("/clientes");
    const listed = page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true });
    await expect(listed).toHaveCount(1);
    await goTo(page, "Negócios");
    await page.getByRole("button", { name: /^Mover .*Bia Teste/ }).filter({ visible: true }).click();
    await page.getByRole("dialog").getByRole("radio", { name: "Fechado", exact: true }).click();
    await press(page, "Mover");
    await expect(page.getByText("Este negócio não está mais disponível.")).toBeVisible();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    isOffline = true;
    await context.setOffline(true);
    await page.goBack();
    await expect(page).toHaveURL(/clientes$/);
    await page.waitForTimeout(500);
    await expect(listed).toHaveCount(0);
  });

  test("an account without properties keeps the page of the customer", async ({ page }) => {
    const owned = `properties/of-owner/${uuid("b1")}`;
    const workspace = owner.workspace && { ...owner.workspace, permissions: [...owner.workspace.permissions, "property:read"] };
    // The page still thinks that the account has them.
    const workspaces = workspace && [{ id: workspace.id, name: "Imobiliária Exemplo", kind: "agency", role: ana.role }];
    const me = { ...owner, properties_enabled: true, workspace, workspaces };
    await serve(page, { reader: ana, special: (path) => (path === owned ? gone : path === "me" ? { json: { data: me } } : undefined) });
    const refused = page.waitForResponse((response) => response.url().includes(owned));
    await page.goto(`/clientes/${uuid("b1")}`);
    await refused;
    await page.waitForTimeout(500);
    await expect(title(page, "Bia Teste")).toBeVisible();
    await expect(page.locator("#contato").filter({ visible: true })).toHaveCount(1);
    await expect(page.locator("#imoveis")).toHaveCount(0);
  });

  const deal1 = `deals/${uuid("d1")}`;
  for (const { what, list, record, gonePath, heading, panel, field } of [
    { what: "customer: the history", list: "Clientes", record: bia, gonePath: `${bia}/timeline`, heading: "Não encontramos este cliente", panel: "Editar Contato", field: "Nome" },
    { what: "deal: the history", list: "Negócios", record: deal1, gonePath: `${deal1}/timeline`, heading: "Não encontramos este negócio", panel: "Editar Imóvel e valores", field: "Título do imóvel (opcional)" },
    { what: "deal: the checklist", list: "Negócios", record: deal1, gonePath: `${deal1}/checklist`, heading: "Não encontramos este negócio", panel: "Editar Imóvel e valores", field: "Título do imóvel (opcional)" },
  ]) {
    test(`${what} is gone, and the record fails to read until the last attempt`, async ({ page }) => {
      let isGone = false;
      await page.clock.install();
      await serve(page, {
        special: (path) => (!isGone ? undefined : path === record ? failure : path === gonePath ? gone : undefined),
      });
      await page.goto(list === "Clientes" ? "/clientes" : "/negocios");
      await open(page, "Bia Teste");
      await press(page, panel);
      await page.getByRole("dialog").getByLabel(field, { exact: true }).fill(typed);
      await page.goBack();
      await expect(title(page, list)).toBeVisible();
      isGone = true;
      await page.goForward();
      await expect(title(page, heading)).toBeFocused();
      await expectNothingOf(page, "Bia Teste");
      await expect(page.locator("[data-sonner-toast]").filter({ hasText: "O que você digitou não foi salvo." })).toHaveCount(1);
      await page.clock.runFor(20_000);
      await expect(title(page, heading)).toBeVisible();
    });
  }
});

test.describe("a property left behind", () => {
  const house = {
    id: uuid("c1"),
    code: "IM-0042",
    version: 1,
    status: "rented",
    title: "Casa Exemplo",
    title_is_manual: true,
    automatic_title: "Casa, Centro",
    purpose: "sale_and_rent",
    category: "house",
    state: "GO",
    city: "Goiânia",
    district: "Centro",
    total_area_unit: "square_meter",
    sale_price_cents: 50_000_000,
    rent_cents: 250_000,
    guarantees: [],
    reference_points: [],
    missing: [],
    can_manage: false,
    has_price_history: false,
    created_at: "2026-12-22T15:00:00Z",
    updated_at: "2026-12-22T15:00:00Z",
  } as Schemas["PropertyDto"];
  const party = { contact_id: uuid("b1"), name: "Bia Teste", is_removed: false, has_left: false };
  const rental = {
    id: "locacao",
    version: 1,
    state: "in_force",
    kind: "residential",
    landlords: [party],
    tenants: [party],
    guarantors: [],
    removed_parties: 0,
    starts_on: "2026-01-01",
    term_started_on: "2026-01-01",
    ends_on: null,
    rent_cents: 250_000,
    due_day: 10,
    notices: [],
    can_correct: true,
    can_adjust: true,
    can_undo_adjustment: false,
    can_renew: false,
    can_go_on_without_end: false,
    can_end: true,
    can_undo_ending: false,
    can_remove: false,
    created_at: "2026-12-22T15:00:00Z",
  } as unknown as Schemas["PropertyRentalDto"];
  const at = `properties/${house.id}`;
  const special: Special = (path, method) => {
    if (method !== "GET") return;
    if (path === "properties") return { json: { data: [house], meta: { page: 1, per_page: 20, total: 1 } } };
    if (path === at) return { json: { data: house } };
    if (path === `${at}/owners`) return { json: { data: { property_version: 1, owners: [{ ...party, whatsapp: "+5562999990000" }] } } };
    if (path === `${at}/registry-number`) return { json: { data: { property_version: 1, masked: null } } };
    if (path === `${at}/rentals`) return { json: { data: [rental], meta: { page: 1, per_page: 20, total: 1 }, can_register: false } };
    if (path === `${at}/rentals/situation`) return { json: { data: { is_rented: true, starts_on: "2026-01-01", ends_on: null } } };
    if (path === `${at}/photos`) return { json: { data: [], meta: { version: 1 } } };
  };
  const everything = ["customer:read", "customer:write", "customer:document", "property:read", "property:write", "property:manage"];

  // Answers how to change what the person may do, as another computer would.
  async function open(page: Page) {
    let permissions = everything;
    await page.clock.install();
    await serve(page, { special });
    await page.route("**/api/me", (route) => {
      const workspace = { ...owner.workspace, role: caio.role, permissions };
      const workspaces = [{ id: workspace.id, name: "Conta Exemplo", kind: "individual", role: caio.role }];
      const can_register_properties = permissions.includes("property:write");
      return route.fulfill({ json: { data: { ...owner, properties_enabled: true, can_register_properties, workspaces, workspace } } });
    });
    await page.goto("/imoveis");
    await page.getByRole("link", { name: /Casa Exemplo/ }).filter({ visible: true }).first().click();
    await expect(title(page, "Casa Exemplo")).toBeVisible();
    return async (next: string[]) => {
      permissions = next;
      const read = page.waitForResponse("**/api/me");
      await page.evaluate(() => window.dispatchEvent(new Event("focus")));
      await page.clock.runFor(1_000);
      await read;
    };
  }
  const sheet = (page: Page) => page.getByRole("dialog").filter({ visible: true });
  async function leave(page: Page) {
    await page.goBack();
    await expect(title(page, "Imóveis")).toBeVisible();
  }

  for (const { name, behind, field, text } of [
    { name: "Editar Descrição", behind: undefined, field: "Descrição", text: "Texto digitado" },
    { name: /^Encerrar da locação/, behind: /^Mais ações da locação/, field: /^Motivo/, text: "Texto digitado" },
  ]) {
    test(`${name}: what was typed is there after more minutes than the cache keeps`, async ({ page }) => {
      await open(page);
      await openAll(page);
      if (behind) await page.getByRole("button", { name: behind }).click();
      await page.getByRole("button", { name }).click();
      const box = sheet(page).getByRole("textbox", { name: field });
      await box.fill(text);
      await leave(page);
      await page.clock.runFor(6 * 60_000);
      await page.goForward();
      await expect(box).toHaveValue(text);
      await page.clock.runFor(1_000);
      await expect(box).toHaveValue(text);
    });
  }

  test("a permission lost meanwhile takes it away at once, says that the text is gone, and shows nothing of before without the API", async ({ page }) => {
    const change = await open(page);
    // What the closed rows say of the rental and of the papers is only for who sees the documents.
    const rentalRow = page.getByRole("button", { name: /^Locação / }).filter({ visible: true });
    const papersRow = page.getByRole("button", { name: /^Matrícula/ }).filter({ visible: true });
    await expect(rentalRow).toHaveAccessibleName(/Em vigor · R\$\s2\.500,00/);
    await expect(papersRow).toHaveCount(1);
    await page.getByRole("button", { name: /^Descrição / }).click();
    await page.getByRole("button", { name: "Editar Descrição" }).click();
    await sheet(page).getByRole("textbox", { name: "Descrição" }).fill("Texto digitado");
    await leave(page);
    // The link goes away when the page knows about the permission, and not only when the answer arrives.
    const removed = page.getByRole("link", { name: "Imóveis removidos" }).filter({ visible: true });
    await expect(removed).toBeVisible();
    await change(everything.filter((permission) => permission !== "customer:document" && permission !== "property:manage"));
    await expect(removed).toHaveCount(0);
    await page.route(`**/api/${at}`, (route) => route.fulfill({ status: 400, json: { error: { code: "error", field: null, message: "Erro" } } }));
    await page.goForward();
    await expect(page.getByText("O que você digitou não foi salvo.")).toHaveCount(1);
    await expect(page.getByText("Não foi possível carregar este imóvel.")).toBeVisible();
    await expect(sheet(page)).toHaveCount(0);
    await expect(title(page, "Casa Exemplo")).toHaveCount(0);
    await expect(rentalRow).toHaveCount(0);
    await expect(page.getByText(/Bia Teste|2\.500,00/).filter({ visible: true })).toHaveCount(0);
    await page.unroute(`**/api/${at}`);
    await page.getByRole("button", { name: "Tentar novamente" }).click();
    await expect(title(page, "Casa Exemplo")).toBeVisible();
    await expect(rentalRow).toHaveAccessibleName(/^Locação Alugado/);
    await expect(rentalRow).not.toHaveAccessibleName(/R\$/);
    await expect(papersRow).toHaveCount(0);
    await expect(sheet(page)).toHaveCount(0);
  });
});

test("the role chosen for a member is there after more minutes than the cache keeps", async ({ page }) => {
  await page.clock.install();
  await serve(page, { reader: ana });
  await page.goto("/configuracoes");
  await page.getByRole("link", { name: /^Membros/ }).filter({ visible: true }).first().click();
  await page.getByRole("button", { name: /^Gerenciar Caio/ }).filter({ visible: true }).click();
  const sheet = page.getByRole("dialog").filter({ visible: true });
  const role = sheet.getByRole("radio", { checked: false }).first();
  const name = await role.getAttribute("value");
  await role.click();
  await page.goBack();
  await expect(title(page, "Configurações")).toBeVisible();
  await page.clock.runFor(6 * 60_000);
  await page.goForward();
  await page.clock.runFor(1_000);
  await expect(sheet.getByRole("radio", { checked: true })).toHaveAttribute("value", name ?? "");
  await expect(page.getByText("O que você digitou não foi salvo.")).toHaveCount(0);
});

test.describe("Financeiro left behind", () => {
  const books = [
    { id: "empresa", name: "Empresa Exemplo", kind: "business", version: 1, member_ids: [] },
    { id: "pessoal", name: "Pessoal", kind: "personal", version: 1, member_ids: [] },
  ];
  const none = { charges: 0, amount: 0 };

  // The sheet is of the second book: a page that read the address of another one would go to the first.
  async function leaveTyping(page: Page) {
    const now = { books, isDown: false };
    await page.clock.install();
    await serve(page, {
      reader: ana,
      special: (path, method) => {
        if (method !== "GET" || !path.startsWith("finance/")) return;
        if (path === "finance/books") return { json: { data: now.books } };
        if (now.isDown) return { status: 400, json: { error: { code: "error", field: null, message: "Erro" } } };
        if (path.endsWith("/catalog")) {
          return { json: { data: { accounts: [], cards: [], categories: [], subcategories: [], ids_with_entries: [] } } };
        }
        if (path.endsWith("/charges")) {
          return { json: { data: [], totals: { late: none, late_deactivated: none }, responsibles: [] } };
        }
        if (path === "finance/charge-notices") return { json: { data: [], meta: { page: 1, per_page: 5, total: 0 }, books: [] } };
        if (path === "finance/commissions") {
          return { json: { data: [], meta: { page: 1, per_page: 20, total: 0 }, counts: { to_review: 0, issues: 0 } } };
        }
        return { status: 400, json: { error: { code: "error", field: null, message: "Erro" } } };
      },
    });
    await page.goto("/clientes");
    await expect(title(page, "Clientes")).toBeVisible();
    await page.getByRole("link", { name: "Financeiro" }).filter({ visible: true }).first().click();
    // The page writes the book in the address as it opens, and a tap at that very moment is lost.
    await expect(page).toHaveURL(/livro=empresa/);
    await page.getByRole("link", { name: "Cobranças" }).filter({ visible: true }).first().click();
    await expect(title(page, "Cobranças")).toBeVisible();
    await page.getByRole("combobox", { name: "Livro" }).filter({ visible: true }).selectOption("pessoal");
    await expect(page).toHaveURL(/livro=pessoal/);
    await page.getByRole("button", { name: "Nova cobrança" }).filter({ visible: true }).first().click();
    const box = page.getByRole("dialog").filter({ visible: true }).getByRole("textbox", { name: "Cobrança" });
    await box.fill("Texto digitado");
    await page.evaluate(() => history.go(-3));
    await expect(title(page, "Clientes")).toBeVisible();
    const comeBack = () => page.evaluate(() => history.go(3));
    return { now, box, comeBack };
  }

  test("what was typed in a book is there after more minutes than the cache keeps", async ({ page }) => {
    const { box, comeBack } = await leaveTyping(page);
    await page.clock.runFor(6 * 60_000);
    await comeBack();
    await expect(box).toHaveValue("Texto digitado");
    await page.clock.runFor(1_000);
    await expect(box).toHaveValue("Texto digitado");
    await expect(page.getByText("O que você digitou não foi salvo.")).toHaveCount(0);
  });

  test("the whole of Financeiro lost meanwhile takes the text away and says so", async ({ page }) => {
    const { box, comeBack } = await leaveTyping(page);
    const workspace = { ...owner.workspace, role: "broker", permissions: ["customer:read", "customer:write"] };
    await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, workspace } } }));
    const read = page.waitForResponse("**/api/me");
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await page.clock.runFor(1_000);
    await read;
    await expect(page.getByRole("link", { name: "Financeiro" }).filter({ visible: true })).toHaveCount(0);
    await comeBack();
    await expect(page.getByText("Acesso não permitido")).toBeVisible();
    await expect(page.getByText("O que você digitou não foi salvo.")).toHaveCount(1);
    await expect(box).toHaveCount(0);
  });

  test("the reviews of the fees turned off meanwhile take the page and its sheet away and say so", async ({ page }) => {
    await page.clock.install({ time: new Date("2026-12-23T15:00:00Z") });
    const fee: Schemas["RentalFeeDto"] = {
      id: uuid("a1"),
      status: "to_review",
      kind: "administration",
      property_code: "IM-0042",
      month: "2026-11",
      happened_on: "2026-12-10",
      amount: 25_000,
    };
    const empty = { data: [], meta: { page: 1, per_page: 20, total: 0 }, counts: { to_review: 0, issues: 0 } };
    await serve(page, {
      reader: ana,
      special: (path, method) => {
        if (method !== "GET" || !path.startsWith("finance/")) return;
        if (path === "finance/books") return { json: { data: books } };
        if (path === "finance/commissions") return { json: empty };
        if (path === "finance/rental-fees") {
          return { json: { data: [fee], meta: { page: 1, per_page: 20, total: 1 }, counts: { to_review: 1, issues: 0 } } };
        }
        if (path === "finance/charge-notices") return { json: { data: [], meta: { page: 1, per_page: 5, total: 0 }, books: [] } };
        if (path.endsWith("/catalog")) {
          const categories = [{ id: uuid("a2"), name: "Outras receitas", group: "income", version: 1 }];
          return { json: { data: { accounts: [], cards: [], categories, subcategories: [], ids_with_entries: [] } } };
        }
        return { status: 400, json: { error: { code: "error", field: null, message: "Erro" } } };
      },
    });
    const now = { rental_fees_enabled: true };
    await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, ...now } } }));
    await page.goto("/financeiro/taxas-de-aluguel");
    await page.getByRole("button", { name: /^Confirmar: Taxa de administração/ }).click();
    const sheet = page.getByRole("dialog", { name: "Confirmar taxa" });
    await sheet.getByLabel("Categoria").selectOption("Outras receitas");
    now.rental_fees_enabled = false;
    const read = page.waitForResponse("**/api/me");
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await page.clock.runFor(1_000);
    await read;
    await expect(title(page, "Página não encontrada")).toBeVisible();
    await expect(page.getByText("O que você digitou não foi salvo.")).toHaveCount(1);
    await expect(sheet).toHaveCount(0);
  });

  test("a book lost meanwhile takes the text away and says so, also when its readings fail", async ({ page }) => {
    const { now, box, comeBack } = await leaveTyping(page);
    now.books = books.slice(0, 1);
    now.isDown = true;
    await comeBack();
    await page.clock.runFor(1_000);
    await expect(page.getByText("Livro não encontrado")).toBeVisible();
    await expect(page.getByText("O que você digitou não foi salvo.")).toHaveCount(1);
    await expect(box).toHaveCount(0);
  });
});

for (const failure of ["is still loading", "fails"]) {
  test(`a label chosen before leaving is saved when the list ${failure} on the way back`, async ({ page }) => {
    const vip = { id: uuid("e1"), name: "VIP", color: "blue", version: 1 };
    const missing = { deal: [], contacts: [{ contact_id: uuid("b1"), name: "Bia Teste", fields: ["address"] }] };
    const closed = { id: uuid("f3"), kind: "closed", name: "Fechado" };
    let isBack = false;
    const saved: unknown[] = [];
    await page.clock.install();
    await serve(page, {
      reader: ana,
      special: async (path, method) => {
        if (path === "stages") return { json: { data: [...stages, closed] } };
        if (path === "labels") {
          if (isBack && failure === "fails") return { status: 500, json: { error: { code: "internal", field: null, message: "x" } } };
          if (isBack) await new Promise(() => {});
          return { json: { data: [vip] } };
        }
        if (path === `deals/${uuid("d1")}`) return { json: { data: { ...deal("d1", "Bia Teste"), missing } } };
        if (method !== "PATCH") return;
        if (path.endsWith("/labels")) {
          saved.push(path);
          return { json: { data: [vip] } };
        }
        return { json: { data: contact("b1", "Bia Teste") } };
      },
    });
    await page.goto(`/negocios/${uuid("d1")}`);
    await page.getByRole("region", { name: "Participantes" }).getByRole("link", { name: "Bia Teste", exact: true }).click();
    await page.getByRole("button", { name: "Editar Perfil e origem" }).click();
    const sheet = page.getByRole("dialog").filter({ visible: true });
    await sheet.getByRole("checkbox", { name: "VIP" }).click();
    await page.goBack();
    // Closing the deal reads who buys: that keeps the record in memory, and not the list of labels.
    await page.getByRole("button", { name: "Fechar negócio" }).filter({ visible: true }).click();
    await expect(sheet.getByRole("form", { name: "Dados de Bia Teste" })).toBeVisible();
    await page.clock.runFor(61 * 60_000);
    isBack = true;
    await page.goForward();
    await expect(sheet.getByRole("checkbox", { name: "Comprador" })).toBeVisible();
    if (failure === "fails") {
      await page.clock.runFor(20_000);
      await expect(sheet.getByText("Não foi possível carregar.")).toBeVisible();
    }
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Dados salvos.")).toBeVisible();
    expect(saved).toHaveLength(1);
  });
}

test.describe("an answer that arrives with the page left behind", () => {
  const typed = "Texto digitado";
  // A failure of the server does not say whether it was saved. A refusal says that it was not.
  const internal = { status: 500, json: { error: { code: "internal", field: null, message: "x" } } };
  const refused = { status: 422, json: { error: { code: "invalid", field: null, message: "Recusado." } } };
  const outdated = { status: 403, json: { error: { code: "terms_outdated", field: null, message: "x" } } };
  const gone = { status: 404, json: { error: { code: "not_found", field: null, message: "x" } } };
  const press = (page: Page, name: string) => page.getByRole("button", { name, exact: true }).filter({ visible: true }).first().click();
  const lost = (page: Page) => page.getByText("O que você digitou não foi salvo.");
  const said = ({ name }: Form, reply: Reply, when = "") =>
    reply === internal
      ? `O envio de “${name}” pode ter sido salvo. Confira antes de repetir.`
      : `O envio de “${name}” falhou${when}`;
  const forms = {
    Contato: { list: "/clientes", path: `contacts/${uuid("b1")}`, name: "Editar Contato", label: "Nome", save: "Salvar", saved: undefined },
    Comentário: { list: "/negocios", path: `deals/${uuid("d1")}`, name: "Comentário", label: "Escreva um comentário", save: "Comentar", saved: "Comentário salvo." },
    Descrição: { list: "/negocios", path: `deals/${uuid("d1")}`, name: "Descrição", label: "Descrição", save: "Salvar", saved: "Dados salvos." },
  };
  type Form = (typeof forms)[keyof typeof forms];

  // Sends with the page in sight, and leaves it before the answer.
  async function sendAndLeave(page: Page, { list, path, name, label, save }: Form) {
    const answer = Promise.withResolvers<Reply>();
    const state = { sent: 0, isGone: false };
    await serve(page, {
      reader: ana,
      special: async (asked, method) => {
        if (method === "GET") return state.isGone && asked === path ? gone : undefined;
        state.sent += 1;
        return answer.promise;
      },
    });
    await page.goto(list);
    await page.getByRole("link", { name: "Bia Teste", exact: true }).filter({ visible: true }).first().click();
    if (name === "Editar Contato") await press(page, name);
    if (name === "Descrição") await press(page, "Adicionar descrição");
    const box = page.getByRole("textbox", { name: label, exact: true }).filter({ visible: true });
    await box.fill(typed);
    await press(page, save);
    await expect.poll(() => state.sent).toBe(1);
    await page.goBack();
    await expect(page).toHaveURL(new RegExp(`${list}$`));
    return { answer, box, state };
  }

  for (const [area, form] of Object.entries(forms)) {
    for (const [what, reply] of [["a failure", internal], ["a refusal", refused], ["new terms", outdated]] as const) {
      test(`${area}: ${what} is said there, and is in the form on the way back, with the focus`, async ({ page }) => {
        const { answer, box, state } = await sendAndLeave(page, form);
        answer.resolve(reply);
        await expect(page.getByText(said(form, reply, " depois que você saiu da página"))).toHaveCount(1);
        await page.goForward();
        await expect(box).toHaveValue(typed);
        await expect(page.locator("[data-slot=save-failure]").filter({ visible: true })).toBeFocused();
        expect(state.sent).toBe(1);
      });
    }
  }

  test("Contato: the field that the API refuses has the focus on the way back", async ({ page }) => {
    const { answer, box } = await sendAndLeave(page, forms.Contato);
    answer.resolve({ status: 422, json: { error: { code: "invalid", field: "name", message: "Informe o nome completo." } } });
    await expect(page.getByText("O envio de “Editar Contato” falhou depois que você saiu da página.")).toHaveCount(1);
    await page.goForward();
    await expect(box).toHaveValue(typed);
    await expect(box).toBeFocused();
    await expect(page.getByText("Informe o nome completo.").filter({ visible: true })).toHaveCount(1);
  });

  test("Contestar: an answer that is lost is not said to have failed, there or in the form", async ({ page }) => {
    const answer = Promise.withResolvers<Reply>();
    let sent = 0;
    await serve(page, {
      special: (path, method) => {
        if (path === "erasure-requests") return { json: { data: [erasure], meta: { page: 1, per_page: 20, total: 1 } } };
        if (method !== "POST" || !path.endsWith("/contest")) return undefined;
        sent += 1;
        return answer.promise;
      },
    });
    await page.goto("/clientes");
    await toContact(page, "Bia Teste");
    await press(page, "Contestar");
    const sheet = page.getByRole("dialog", { name: "Contestar o pedido" });
    await sheet.getByRole("textbox").fill("Ainda atendo.");
    await sheet.getByRole("button", { name: "Enviar contestação" }).click();
    await expect.poll(() => sent).toBe(1);
    await page.goBack();
    await expect(page).toHaveURL(/\/clientes$/);
    answer.resolve(internal);
    const text = "Não deu para confirmar se a contestação foi enviada. Confira no pedido antes de tentar de novo.";
    await expect(page.locator("[data-sonner-toast]").getByText(text)).toHaveCount(1);
    await page.goForward();
    await expect(sheet.locator("[data-slot=save-failure]")).toHaveText(text);
    await expect(sheet.locator("[data-slot=save-failure]")).toBeFocused();
    await expect(sheet.getByRole("textbox")).toHaveValue("Ainda atendo.");
  });

  for (const area of ["Comentário", "Descrição"] as const) {
    for (const [what, reply] of [
      ["saved", { json: { data: { id: uuid("d1"), version: 2 } } }],
      ["failed", internal],
      ["refused", refused],
    ] as const) {
      test(`${area}: the deal is gone while it is sent, and only the sending says what came of it, ${what}`, async ({ page }) => {
        const { saved } = forms[area];
        const { answer, state } = await sendAndLeave(page, forms[area]);
        state.isGone = true;
        await page.goForward();
        await expect(title(page, "Não encontramos este negócio")).toBeVisible();
        await page.waitForTimeout(300);
        await expect(lost(page)).toHaveCount(0);
        answer.resolve(area === "Comentário" && what === "saved" ? { ...reply, status: 201 } : reply);
        await expect(page.getByText(what === "saved" ? saved : said(forms[area], reply))).toHaveCount(1);
        await expect(lost(page)).toHaveCount(0);
      });
    }

    test(`${area}: with the page in sight, the deal is gone and the text that was not sent is said to be lost, once`, async ({ page }) => {
      let isGone = false;
      await serve(page, { reader: ana, special: (asked) => (isGone && asked === `deals/${uuid("d1")}` ? gone : undefined) });
      await page.goto(`/negocios/${uuid("d1")}`);
      if (area === "Descrição") await press(page, "Adicionar descrição");
      await page.getByRole("textbox", { name: forms[area].label, exact: true }).fill(typed);
      isGone = true;
      await page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")));
      await expect(title(page, "Não encontramos este negócio")).toBeVisible();
      await expect(lost(page)).toHaveCount(1);
    });
  }
});
