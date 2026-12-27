import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";
import { openRecordRows } from "./record-rows";

test.beforeEach(({ context }) => openRecordRows(context));

type Schemas = components["schemas"];
type Erasure = Schemas["ErasureDto"];

const name = (first: string) => `${first} ${"Sobrenome ".repeat(20)}`.slice(0, 119) + "o";
const caio = { id: "membro-caio", name: name("Caio"), role: "broker" as const };
const ana = { id: "membro-ana", name: "Ana Exemplo", role: "owner" as const };
const reason = "A pessoa pediu por escrito, na visita de ontem. ".repeat(11).slice(0, 500);
const bia: Schemas["ContactDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  version: 3,
  contact_type: "person",
  name: name("Bia"),
  whatsapp: "+5562999990000",
  profession: "Arquiteta",
  profiles: ["buyer"],
  labels: [],
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
  origin: { ownership: "broker", owner_id: caio.id, assignee_id: caio.id, changed_by_others: [], repeated: [] },
};
// Far from today: which side of a term the reader is on comes from the API, except once it is over.
const until = { contest_until: "2099-01-03", attach_until: "2099-01-13" };
const over = { contest_until: "2026-12-20" };
const contested = { contested_at: "2026-12-24T15:00:00Z", contest_reason: "Ainda atendo esta pessoa." };
const attached = { attached_at: "2026-12-25T15:00:00Z", attached_by_id: ana.id };
const situations: Record<string, Partial<Erasure>> = {
  waiting: {},
  attached: { block: "rg", ...attached },
  contested: { block: "address", ...contested, attach_until: until.attach_until },
  both: { document_id: "arquivo", document_kind: "proof_of_income", ...contested, ...attached },
  retained: { block: "document", retained_until: "2099-05-10" },
  ended: { block: "profession", ...over },
};
const closing = (id: string, title: string | null, more = {}): Schemas["ErasureClosingDto"] => ({
  closing_id: id,
  deal_id: `negocio-${id}`,
  property_title: title,
  closed_on: "2026-12-20",
  closed_by_id: caio.id,
  recorded_at: "2026-12-24T17:10:00Z",
  is_confirmed: false,
  keeps_until: "2099-12-20",
  ...more,
});
const question: Partial<Erasure> = {
  ...over,
  attach_needs_password: true,
  can_attach: false,
  can_answer_closing: true,
  waits_for_answer: true,
  waiting_since: "2026-12-24T17:10:00Z",
  is_late: true,
  closings: [closing("1", "Apartamento Exemplo ".repeat(10).trim()), closing("2", null)],
};

function request(situation: string, isBroker: boolean): Erasure {
  const it = situations[situation];
  const isLate = situation === "ended" || situation === "retained";
  return {
    id: situation,
    contact_id: bia.id,
    contact_name: bia.name,
    is_contact_removed: false,
    is_only_agency_copy: false,
    broker_id: caio.id,
    requested_by_id: ana.id,
    reason,
    status: "open",
    created_at: "2026-12-23T15:00:00Z",
    contest_until: until.contest_until,
    attach_needs_password: false,
    can_contest: isBroker && !it?.contested_at && !isLate,
    can_attach: !isBroker && !it?.attached_at && !isLate,
    can_cancel: !isBroker,
    can_open_document: !isBroker && Boolean(it?.attached_at),
    can_answer_closing: false,
    closings: [],
    is_late: false,
    nobody_can_answer: false,
    waits_for_answer: false,
    waits_for_property_copy: false,
    ...it,
  };
}

async function serve(page: Page, { reader = ana as typeof ana | typeof caio, open = [] as string[], kind = "agency" as "agency" | "individual", isRemoved = false, asks = {} as Partial<Erasure> } = {}) {
  const isBroker = reader === caio;
  const sent: string[] = [];
  const asked: string[] = [];
  let requests = open.map((situation) => ({ ...request(situation, isBroker), ...asks }));
  const current = owner.workspace;
  if (!current) throw new Error("the account of the tests is missing");
  const permissions = isBroker ? ["customer:read", "customer:write", "customer:document"] : current.permissions;
  await page.route("**/api/**", async (route) => {
    const call = route.request();
    const url = new URL(call.url());
    const path = url.pathname.replace("/api/", "");
    const reply = (data: unknown, status = 200) => route.fulfill({ status, json: { data } });
    const list = (data: unknown[], total = data.length) =>
      route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total } } });
    const refuse = (message: string) =>
      route.fulfill({ status: 409, json: { error: { code: "refused", field: null, message } } });
    asked.push(path);
    if (path === "me") {
      const workspaces = [{ id: current.id, name: "Imobiliária Exemplo", kind, role: reader.role }];
      return reply({ ...owner, workspaces, workspace: { ...current, role: reader.role, permissions } });
    }
    if (path === "members") return list([ana, caio].map((one) => ({ ...one, is_current_user: one === reader })));
    if (path === "erasure-requests") {
      if (url.searchParams.has("answerable")) {
        const waiting = requests.filter((one) => one.can_contest || (one.can_attach && one.contested_at) || one.waits_for_answer || one.items_waiting_since);
        return list(waiting.slice(0, 5), waiting.length && 12);
      }
      const status = url.searchParams.get("status");
      return list(requests.filter((one) => !status || one.status === status));
    }
    if (path.endsWith("/arrival")) return reply(null);
    if (path.endsWith("/anonymize")) return reply({ contest_until: until.contest_until, rentals: [], erased_rental_files: [], leaving_units: [], deals_with_other_people: [], properties: [], kept_property_files: [], kept_property_photos: [], erased_property_authorizations: [], kept_property_authorizations: [], arrived_from: [] });
    if (path.endsWith("/erasure-items") && call.method() === "GET") {
      return reply({
        properties: [{ id: "so-dela", code: "IM-0001", title: "Casa Exemplo", is_removed: false, has_left: false, has_other_owners: false }],
        erased_property_authorizations: [{ ids: ["a", "b"], property_id: "so-dela", code: "IM-0001", is_removed: false, has_left: false, count: 2, signed_files: 1 }],
        erased_rental_files: [{ id: "f", property_id: "so-dela", code: "IM-0001", is_property_removed: false, has_left: false, kind: "contract", sent_at: "2020-05-10T15:00:00Z" }],
        leaving_units: [],
        kept_property_files: [],
        kept_property_photos: [],
        kept_property_authorizations: [],
      } satisfies Schemas["ErasureItemsDto"]);
    }
    if (path === `contacts/${bia.id}`) {
      if (call.method() === "PATCH") {
        return refuse("Quem trouxe este cliente preencheu este dado. Só essa pessoa pode apagar; você pode corrigir.");
      }
      return reply(kind === "agency" ? bia : { ...bia, origin: null });
    }
    if (path === "contacts") return list([bia]);
    if (path === "contacts/removed") {
      const removed = { id: bia.id, name: bia.name, whatsapp_last_digits: "0000", removed_at: "2026-12-23T15:00:00Z", has_open_request: false };
      return list([
        { ...removed, takes_a_request: true, has_open_request: requests.length > 0 },
        { ...removed, id: "davi", name: "Davi Modelo", takes_a_request: true },
        { ...removed, id: "outro", name: "Caio Exemplo", takes_a_request: false },
      ] satisfies Schemas["RemovedContactDto"][]);
    }
    if (path === "finance/charge-notices") {
      return route.fulfill({ json: { data: [], meta: { page: 1, per_page: 5, total: 0 }, books: [] } });
    }
    if (["contact-documents", "stages", "labels"].includes(path)) return reply([]);
    if (call.method() === "GET") return list([], path === "owner-notices" ? 12 : 0);
    sent.push(`${path.split("/").at(-1)} ${call.postData() ?? ""}`);
    if (path.endsWith("/erasure-requests")) {
      const form = call.postData() ?? "";
      const isShown = ["property_ids", "authorization_ids", "rental_file_ids"].every((name) => form.includes(`name="erased_${name}"`));
      // Like the API: nothing is asked about the whole customer when the page did not say what leaves.
      if (!/name="(block|document_id)"/.test(form) && !isShown) {
        return route.fulfill({ status: 409, json: { error: { code: "conflict", field: null, message: "Mudou" } } });
      }
      requests = [{ ...request("waiting", false), is_contact_removed: isRemoved }];
      return reply({ id: "waiting" }, 201);
    }
    if (path.endsWith("/erasure-items")) requests = requests.map((one) => ({ ...one, items_waiting_since: null }));
    if (path.endsWith("/contest")) requests = requests.map((one) => ({ ...one, ...contested, can_contest: false }));
    if (path.endsWith("/cancel")) requests = [];
    if (path.endsWith("/closing-answer")) requests = requests.map((one) => ({ ...one, can_answer_closing: false, waits_for_answer: false, closings: [] }));
    return route.fulfill({ status: 204 });
  });
  return { sent, asked };
}

const shot = (page: Page, file: string) =>
  process.env.SHOTS ? page.screenshot({ path: `${process.env.SHOTS}/${file}.png` }) : undefined;
const record = `/clientes/${bia.id}`;
const all = Object.keys(situations);

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test.describe(`${width} px, ${colorScheme}`, () => {
      const at = `${width}-${colorScheme}`;
      const open = async (page: Page, path: string) => {
        await page.setViewportSize({ width, height: 800 });
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        await page.goto(path);
      };

      test("the owner asks for the whole customer, and then cancels", async ({ page }) => {
        const { sent } = await serve(page);
        await open(page, record);
        await page.getByRole("button", { name: "Pedir para apagar" }).click();
        const sheet = page.getByRole("dialog", { name: "Pedir para apagar dados" });
        await expect(sheet.getByText(/pode contestar até o fim do dia 03\/01\/2099/)).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `pedir-${at}`);
        await sheet.getByRole("textbox", { name: "Motivo" }).fill("Pediu por e-mail");
        await sheet.getByLabel("Arquivo", { exact: true }).setInputFiles({
          name: `${"pedido-".repeat(20)}.pdf`,
          mimeType: "application/pdf",
          buffer: Buffer.from("%PDF-1.7"),
        });
        await sheet.getByLabel("Senha atual").fill("senha inventada");
        await expectAccessible(page, width);
        await shot(page, `pedir-fim-${at}`);
        await sheet.getByRole("button", { name: "Enviar pedido" }).click();
        await expect(page.getByRole("heading", { name: "Pedido para apagar todos os dados do cliente" })).toBeFocused();
        await expect(page.getByRole("button", { name: "Pedir para apagar" })).toHaveCount(0);
        expect(sent).toHaveLength(1);
        await page.getByRole("button", { name: "Cancelar pedido" }).click();
        await page.getByRole("alertdialog").getByRole("button", { name: "Cancelar pedido" }).click();
        await expect(page.getByText("Pedido cancelado. Nada foi apagado.")).toBeVisible();
        await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
        await expect(page.getByRole("button", { name: "Pedir para apagar" })).toBeVisible();
      });

      test("the owner asks for a removed customer, whose name is no link among the requests", async ({ page }) => {
        const { sent } = await serve(page, { isRemoved: true });
        await open(page, "/clientes/removidos");
        await expect(page.getByRole("button", { name: /^Anonimizar/ })).toHaveCount(1);
        await expectAccessible(page, width);
        await shot(page, `removidos-${at}`);
        const opener = page.getByRole("button", { name: /^Pedir para apagar dados de Bia/ });
        await opener.click();
        const sheet = page.getByRole("dialog", { name: "Pedir para apagar dados" });
        await expect(sheet.getByText(/pode contestar até o fim do dia 03\/01\/2099/)).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `removidos-pedir-${at}`);
        await sheet.getByRole("textbox", { name: "Motivo" }).fill("Pediu por e-mail");
        await sheet.getByLabel("Senha atual").fill("senha inventada");
        await sheet.getByRole("button", { name: "Enviar pedido" }).click();
        await expect(page.getByText("Pedido em aberto")).toBeVisible();
        await expect(page.getByRole(width === 360 ? "listitem" : "row").filter({ hasText: "Pedido em aberto" })).toBeFocused();
        await expect(opener).toHaveCount(0);
        await expectAccessible(page, width);
        await shot(page, `removidos-em-aberto-${at}`);
        expect(sent).toHaveLength(1);
        await page.getByRole("link", { name: "Ver pedidos para apagar dados" }).click();
        await expect(page.getByRole("heading", { level: 2, name: "Apagar todos os dados do cliente" })).toBeVisible();
        await expect(page.getByText(bia.name).filter({ visible: true })).toHaveCount(1);
        await expect(page.getByRole("link", { name: bia.name })).toHaveCount(0);
        await expectAccessible(page, width);
      });

      for (const reader of [ana, caio]) {
        test(`the record shows every situation to the ${reader.role}`, async ({ page }) => {
          await serve(page, { reader, open: all });
          await open(page, record);
          await expect(page.getByRole("heading", { name: /^Pedido para apagar/ })).toHaveCount(all.length);
          await expect(page.getByRole("button", { name: /Abrir pedido escrito/ })).toHaveCount(reader === ana ? 2 : 0);
          await expect(page.getByRole("button", { name: "Contestar" })).toHaveCount(reader === caio ? 2 : 0);
          await expectAccessible(page, width);
          await shot(page, `ficha-${reader.role}-${at}`);
        });
      }

      test("the owner answers about a deal closed after the request", async ({ page }) => {
        const { sent } = await serve(page, { open: ["waiting"], asks: question });
        await open(page, "/");
        await expect(page.getByRole("link", { name: /^Responder ao pedido/ })).toBeVisible();
        // What has a term by law comes before a suggestion.
        await expect(page.getByRole("region", { name: "Próximos passos" })).toBeVisible();
        await expect(page.getByRole("main").getByRole("region").first()).toHaveAccessibleName(/^Pedidos para apagar dados/);
        await expectAccessible(page, width);
        await open(page, record);
        await expect(page.getByRole("heading", { name: /^Este pedido espera a sua resposta ?, Atrasado$/ })).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `pergunta-${at}`);
        await page.getByRole("button", { name: "Responder" }).click();
        const sheet = page.getByRole("dialog", { name: "Responder sobre o negócio fechado" });
        await sheet.getByRole("radio", { name: /^Não/ }).click();
        await expect(sheet.getByRole("button", { name: "Responder e apagar" })).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `responder-nao-${at}`);
        await sheet.getByRole("radio", { name: /^Sim/ }).click();
        await expectAccessible(page, width);
        await sheet.getByRole("button", { name: "Responder" }).click();
        await expect(page.getByText("Resposta registrada. Os dados ficam guardados.")).toBeVisible();
        await expect(page.getByRole("heading", { name: "Pedido para apagar todos os dados do cliente" })).toBeFocused();
        expect(sent).toEqual(['closing-answer {"keeps_data":true,"closing_ids":["1","2"]}']);
      });

      test("the owner confirms again what leaves with the customer", async ({ page }) => {
        const asks = { ...question, can_answer_closing: false, closings: [], waits_for_answer: false, waiting_since: null, items_waiting_since: "2026-12-20T15:00:00Z" };
        const { sent } = await serve(page, { open: ["waiting"], asks });
        await open(page, "/");
        await expect(page.getByRole("link", { name: /^Conferir o pedido/ })).toBeVisible();
        await expectAccessible(page, width);
        await open(page, record);
        await expect(page.getByRole("heading", { name: `O que será apagado de ${bia.name} mudou. Confira para continuar.` })).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `mudou-${at}`);
        await page.getByRole("button", { name: "Conferir" }).click();
        const sheet = page.getByRole("dialog", { name: "Conferir o que será apagado" });
        await expect(sheet.getByText("IM-0001, Casa Exemplo")).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `conferir-${at}`);
        await sheet.getByLabel("Senha atual").fill("senha inventada");
        await sheet.getByRole("button", { name: "Confirmar e apagar" }).click();
        await expect(page.getByText("Confirmado. Os dados são apagados em seguida.")).toBeVisible();
        await expect(page.getByRole("heading", { name: "Pedido para apagar todos os dados do cliente" })).toBeFocused();
        await expect(page.getByRole("button", { name: "Conferir" })).toHaveCount(0);
        expect(sent).toHaveLength(1);
        expect(JSON.parse(sent[0].slice(sent[0].indexOf("{")))).toEqual({
          current_password: "senha inventada",
          erased_property_ids: ["so-dela"],
          erased_authorization_ids: ["a", "b"],
          erased_rental_file_ids: ["f"],
          leaving_unit_ids: [],
          leaving_reservation_ids: [],
        });
      });

      test("Início leads the broker to the list, where they contest", async ({ page }) => {
        const { sent } = await serve(page, { reader: caio, open: all });
        await open(page, "/");
        await expect(page.getByRole("region", { name: /^Pedidos para apagar dados/ })).toBeVisible();
        await expectAccessible(page, width);
        await shot(page, `inicio-${at}`);
        await page.getByRole("link", { name: "Ver pedidos" }).first().click();
        await expect(page).toHaveURL(/\/clientes\/apagamentos/);
        await expect(page.getByRole("heading", { name: "Pedidos para apagar dados" })).toBeVisible();
        await expect(page.getByRole("heading", { level: 2 })).toHaveCount(all.length);
        await expectAccessible(page, width);
        await shot(page, `lista-${at}`);
        await page.getByRole("button", { name: "Contestar" }).first().click();
        const sheet = page.getByRole("dialog", { name: "Contestar o pedido" });
        await sheet.getByRole("textbox").fill("Ainda atendo");
        await expectAccessible(page, width);
        await shot(page, `contestar-${at}`);
        await sheet.getByRole("button", { name: "Enviar contestação" }).click();
        await expect(page.getByText("Contestação enviada.")).toBeVisible();
        expect(sent).toEqual(['contest {"reason":"Ainda atendo","is_attached":false}']);
      });
    });
  }
}

test("emptying what the broker filled in leads to a request for that data only", async ({ page }) => {
  const { sent } = await serve(page);
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto(record);
  await page.getByRole("button", { name: "Editar Sobre a pessoa" }).click();
  await page.getByRole("textbox", { name: /^Profissão/ }).fill("");
  await page.getByRole("button", { name: "Salvar" }).click();
  const button = page.getByRole("button", { name: "Pedir para apagar profissão" });
  await expect(button).toBeVisible();
  await expectAccessible(page, 360);
  await shot(page, "recusa-360-light");
  await button.click();
  const sheet = page.getByRole("dialog", { name: "Pedir para apagar dados" });
  await expect(sheet.getByRole("heading", { name: "Pedir para apagar dados" })).toBeFocused();
  await expect(sheet.getByText(/Apaga de vez: profissão de Bia/)).toBeVisible();
  await sheet.getByRole("textbox", { name: "Motivo" }).fill("Pediu por e-mail");
  await sheet.getByLabel("Senha atual").fill("senha inventada");
  await sheet.getByRole("button", { name: "Enviar pedido" }).click();
  await expect(sheet).toHaveCount(0);
  expect(sent[0]).toMatch(/name="block"\s+profession/);
});

test("the three tabs and the sheet fit in 320 px, and its button can be reached at 320x256", async ({ page }) => {
  await serve(page, { open: all });
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto("/clientes/apagamentos");
  await expect(page.getByRole("heading", { level: 2 })).toHaveCount(all.length);
  await expectAccessible(page, 320);
  await shot(page, "lista-320-light");
  await page.setViewportSize({ width: 320, height: 256 });
  await page.getByRole("button", { name: "Anexar pedido escrito" }).first().click();
  const send = page.getByRole("dialog").getByRole("button", { name: "Anexar", exact: true });
  await send.scrollIntoViewIfNeeded();
  await expect(send).toBeInViewport({ ratio: 1 });
  await expectAccessible(page, 320);
});

test("an individual account keeps Anonimizar and asks for no request", async ({ page }) => {
  const { asked } = await serve(page, { kind: "individual" });
  await page.goto(record);
  await expect(page.getByRole("button", { name: "Anonimizar" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Pedir para apagar" })).toHaveCount(0);
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await page.goto("/clientes/apagamentos");
  await expect(page.getByText("Acesso não permitido")).toBeVisible();
  expect(asked).not.toContain("erasure-requests");
});
