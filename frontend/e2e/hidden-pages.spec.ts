import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expect, owner, test } from "./test";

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
  is_only_agency_copy: false, waits_for_answer: false,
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
    const list = (data: unknown[]) => route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } });
    if (path === "me") {
      const workspaces = [{ id: current.id, name: "Imobiliária Exemplo", kind: "agency", role: reader.role }];
      return reply({ ...owner, workspaces, workspace: { ...current, role: reader.role, permissions } });
    }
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
    if (path === "deals") return list(deals);
    const opened = deals.find(({ id }) => path === `deals/${id}`);
    if (opened) return reply(deal(opened.id.slice(-2), opened.customer.name));
    if (path.endsWith("/checklist") || ["contact-documents", "labels"].includes(path)) return reply([]);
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
        await page.getByRole("link", { name: "Bia Teste" }).filter({ visible: true }).click();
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
    expect(await copies(page, "aviso-do-pedido")).toEqual([true, false]);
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
          const preview: Schemas["AnonymizationPreviewDto"] = {
            contest_until: "2099-01-03", rentals: [], erased_rental_files: [], deals_with_other_people: [], same_person: [], arrived_from: [], properties: [],
            kept_property_files: [], kept_property_photos: [], kept_property_authorizations: [], erased_property_authorizations: [],
          };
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
      } else {
        await expect(sheet.getByLabel("Motivo")).toHaveValue("");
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
        const reason = sheet.getByLabel("Motivo");
        // Blank, or still the one being sent, when the person is faster than the page.
        await expect(reason).toHaveValue(isLate ? "A pessoa pediu." : /^(A pessoa pediu\.)?$/);
        if ((await reason.inputValue()) !== "") {
          await expect(sheet.getByRole("button", { name: /^Enviando/ })).toBeVisible();
          await sheet.getByLabel("Senha atual", { exact: true }).press("Enter");
        }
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
          await expect(notice.or(sheet.getByRole("alert"))).toContainText(refused);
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
      await page.getByRole("link", { name: "Bia Teste" }).filter({ visible: true }).first().click();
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
      await page.getByRole("link", { name: "Bia Teste" }).filter({ visible: true }).click();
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
      // The hidden sheet may have dropped its comparison by now, and reads it again when shown.
      expect(leftOpen ? [[false, true], [true]] : [[true]]).toContainEqual(await copies(page, "origens-diferentes"));
      await expect(page.locator("[role=dialog]")).toHaveCount(leftOpen ? 2 : 1);
      const retry = sheet.getByRole("button", { name: "Tentar novamente" });
      isFailing = false;
      await retry.click();
      await expect(retry).toHaveCount(0);
      await expect.poll(() => focused(page)).toBe(`h3: ${text.slice(0, 60)}`);
    });
  }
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
    await page.getByRole("region", { name: "Participantes" }).getByRole("link", { name: "Bia Teste" }).click();
    await page.getByRole("button", { name: "Editar Perfil e origem" }).click();
    const sheet = page.getByRole("dialog").filter({ visible: true });
    await sheet.getByRole("checkbox", { name: "VIP" }).click();
    await page.goBack();
    // Closing the deal reads who buys: that keeps the record in memory, and not the list of labels.
    await page.getByRole("button", { name: "Fechar negócio" }).filter({ visible: true }).click();
    await expect(sheet.getByRole("form", { name: "Dados de Bia Teste" })).toBeVisible();
    await page.clock.runFor(6 * 60_000);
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
