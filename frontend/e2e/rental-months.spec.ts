import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { dealCounts } from "./deal-counts";
import { expectAccessible } from "./axe";
import { expectInReach, expectNothingLost, largeText, settled } from "./large-text";
import { expectInPlace, middleSizes } from "./middle-sizes";
import { openAll } from "./record-rows";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];
type Detail = Schemas["PropertyRentalMonthDetailDto"];
type Change = Schemas["PropertyRentalMonthChangeDto"];

const longName = "Bia Inventada de Sobrenome Bastante Comprido Para Caber";
const title = "Apartamento de 3 quartos no Residencial Inventado, com título bem comprido para caber em duas linhas";
const created = "2026-12-22T15:00:00Z";
const erasedText = "Uma pessoa desta locação foi anonimizada, e nada mais é registrado nela.";
const property: Schemas["PropertyDto"] = {
  id: "imovel",
  code: "IM-0042",
  version: 1,
  status: "rented",
  title,
  title_is_manual: true,
  automatic_title: "Casa, Centro",
  purpose: "rent",
  category: "house",
  state: "GO",
  city: "Goiânia",
  district: "Centro",
  total_area_unit: "square_meter",
  rent_cents: 250_000,
  guarantees: [],
  reference_points: [],
  missing: [],
  can_manage: false,
  has_price_history: false,
  created_at: created,
  updated_at: created,
};
const party = { contact_id: "bia", name: longName, is_removed: false };

const tenant: Schemas["ContactSummaryDto"] = {
  id: "caio",
  contact_type: "person",
  name: "Caio Exemplo",
  whatsapp: "+5562999990001",
  email: null,
  first_contact_on: "2026-12-01",
  profiles: [],
  labels: [],
};

const rentalOf = (receiver: Schemas["PropertyRentReceiverDto"]): Schemas["PropertyRentalDto"] => ({
  id: "locacao",
  version: 1,
  state: "in_force",
  kind: "residential",
  landlords: [party],
  tenants: [{ ...party, contact_id: "caio" }],
  guarantors: [],
  removed_parties: 0,
  starts_on: "2026-01-01",
  term_started_on: "2026-01-01",
  ends_on: null,
  rent_cents: 250_000,
  condominium_fee_cents: 48_000,
  property_tax_cents: null,
  due_day: 10,
  guarantee: null,
  guarantee_ends_on: null,
  adjustment_index: null,
  next_adjustment_on: null,
  last_adjustment: null,
  management: {
    terms: {
      rent_receiver: receiver,
      fee_cents: null,
      fee_percentage: "10",
      fee_base: "rent",
      transfer_day: receiver === "broker" ? 15 : null,
    },
    monthly_fee_cents: 25_000,
    rent_minus_fee_cents: 225_000,
  },
  brokerage_cents: null,
  ending: null,
  notices: [],
  can_correct: true,
  can_adjust: true,
  can_undo_adjustment: false,
  can_renew: false,
  can_go_on_without_end: false,
  can_end: true,
  can_undo_ending: false,
  can_remove: false,
  created_at: created,
});

const monthOf = (month: string, changes: Partial<Detail> = {}): Detail => ({
  month,
  version: 0,
  rental_version: 1,
  situation: "late",
  rent_receiver: "broker",
  total_cents: 250_000,
  due_on: "2026-12-10",
  days_late: 12,
  missing_cents: 250_000,
  late_cents: 250_000,
  excess_cents: 0,
  to_transfer_cents: 0,
  transfer_on: null,
  advanced_cents: 0,
  fee_to_receive_cents: 0,
  is_to_check: false,
  amounts: { rent_cents: 250_000, condominium_fee_cents: null, property_tax_cents: null, fee_cents: 25_000 },
  contract_fee_cents: 25_000,
  parts: [],
  received_cents: 0,
  late_charges_cents: 0,
  returned_cents: 0,
  earned_fee_cents: 0,
  received_fee_cents: 0,
  deducted_cents: 0,
  transferred_cents: 0,
  by_contract: null,
  landlords: [{ contact_id: "bia", name: longName, is_landlord: true, transferred_cents: 0 }],
  late_tenants: null,
  brokerage: null,
  actions: ["receipt", "transfer", "deduction", "change_amounts", "dismiss"],
  ...changes,
});

// One month with the arithmetic of a rent of R$ 2.500,00 and a fee of 10%: only what the scenes need of the API.
async function serve(
  page: Page,
  {
    isOn = true,
    hasRental = true,
    // Null in a contract that got the charge without this choice.
    payer = "tenant" as Schemas["PropertyRentalChargePayerDto"] | null,
    hasDevelopments = false,
    isFeeOnCharges = false,
    receiver = "broker" as Schemas["PropertyRentReceiverDto"],
    month = {} as Partial<Detail>,
    // What happens to the first record sent: somebody recorded before, its answer is lost, or a person was anonymized.
    first = undefined as "changed" | "lost" | "erased" | undefined,
  } = {},
) {
  let happens = first;
  let hasRemovedParty = false;
  const recorded = new Set<string>();
  let on = isOn;
  let condominiumPayer = payer;
  const { management } = rentalOf(receiver);
  let corrected: Partial<Schemas["PropertyRentalDto"]> = isFeeOnCharges
    ? { management: { terms: { ...management!.terms, fee_base: "rent_and_charges" }, monthly_fee_cents: 29_800, rent_minus_fee_cents: 220_200 } }
    : {};
  let isRegistered = hasRental;
  let november = monthOf("2026-11", { rent_receiver: receiver, ...month });
  let changes: Change[] = [];
  const permissions = [...(owner.workspace?.permissions ?? []), "property:read", "property:write"];
  const user = {
    ...owner,
    properties_enabled: true,
    can_register_properties: true,
    rental_months_enabled: true,
    developments_enabled: hasDevelopments,
    workspace: { ...owner.workspace, permissions },
  };
  const has = (kind: string) => changes.some(({ content }) => content.type === "record" && !content.is_removed && content.kind === kind);

  function calculate() {
    const sum = (kind: string) =>
      changes.reduce(
        (cents, { content }) =>
          content.type === "record" && !content.is_removed && content.kind === kind ? cents + content.amount_cents : cents,
        0,
      );
    const received = sum("receipt") + (month.received_cents ?? 0);
    const paid = received - sum("return");
    const covered = Math.min(paid, 250_000);
    const available = receiver === "broker" ? covered * 0.9 - sum("transfer") : 0;
    november = {
      ...november,
      version: november.version + 1,
      received_cents: received,
      returned_cents: sum("return"),
      missing_cents: 250_000 - covered,
      late_cents: covered === 250_000 ? 0 : receiver === "broker" ? 250_000 - covered : 25_000 - sum("fee"),
      excess_cents: Math.max(0, paid - 250_000),
      earned_fee_cents: covered * 0.1,
      transferred_cents: sum("transfer"),
      to_transfer_cents: Math.max(0, available),
      transfer_on: available > 0 ? "2026-12-15" : null,
      advanced_cents: Math.max(0, -available),
      received_fee_cents: sum("fee"),
      fee_to_receive_cents: receiver === "landlord" ? covered * 0.1 - sum("fee") : 0,
      situation: covered === 250_000 ? "paid" : "late",
      actions: [
        "receipt",
        ...(receiver === "broker" ? (["transfer", "deduction"] as const) : covered > 0 ? (["fee"] as const) : []),
        ...(paid > 250_000 ? (["return"] as const) : []),
        "change_amounts",
        ...(has("receipt") || has("transfer") ? [] : (["dismiss"] as const)),
        "remove_record",
      ],
    };
  }

  function keep(record: Schemas["PropertyRentalMonthRecordBody"]) {
    changes = [
      {
        id: `registro-${changes.length}`,
        changed_at: created,
        changed_by: { name: "Ana Exemplo" },
        content: {
          type: "record",
          is_removed: false,
          kind: record.kind,
          on: record.on,
          amount_cents: record.amount_cents,
          late_charges_cents: record.kind === "receipt" ? (record.late_charges_cents ?? 0) : 0,
          landlord_name: record.kind === "transfer" ? longName : null,
        },
      },
      ...changes,
    ];
    calculate();
  }

  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname.replace("/api/", "");
    const method = request.method();
    const reply = (data: unknown) => route.fulfill({ json: { data } });
    const refuse = (status: number, error: Record<string, unknown>) => route.fulfill({ status, json: { error } });
    const list = (data: unknown[], total = data.length) =>
      route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total } } });
    const about = { property_id: "imovel", rental_id: "locacao", code: "IM-0042", title };
    const months = "properties/imovel/rentals/locacao/months";
    if (path === "me") return reply(user);
    if (path.startsWith("finance")) return route.fallback();
    if (path === "properties/imovel") return reply(property);
    if (path === "properties/imovel/owners") return reply({ property_version: 1, owners: [{ ...party, whatsapp: "+5562999990000" }] });
    if (path === "properties/imovel/rentals") {
      if (method === "POST") {
        isRegistered = true;
        return route.fulfill({ status: 201, json: { data: rentalOf(receiver) } });
      }
      const data = isRegistered ? [{ ...rentalOf(receiver), ...corrected }] : [];
      return route.fulfill({
        json: { data, meta: { page: 1, per_page: 20, total: data.length }, can_register: !isRegistered },
      });
    }
    if (path === "contacts" && !hasRental) return list([tenant]);
    if (path === "properties/imovel/rentals/locacao/files") {
      return route.fulfill({ json: { data: [], can_send: true, can_remove: true } });
    }
    if (path === "properties/imovel/rentals/locacao" && method === "PUT") {
      const { property_tax_payer, terms } = request.postDataJSON() as Schemas["CorrectPropertyRentalBody"];
      if (!property_tax_payer) {
        return refuse(422, { code: "validation_error", field: "property_tax_payer", message: "Escolha quem paga o IPTU." });
      }
      corrected = { ...corrected, version: 2, property_tax_cents: terms.property_tax_cents };
      return reply({ ...rentalOf(receiver), ...corrected });
    }
    if (path.startsWith("properties/imovel/rentals/locacao/") && path.endsWith("-previews")) {
      const amounts = { old_total_cents: 250_000, new_total_cents: 260_000, old_fee_cents: 25_000, new_fee_cents: 26_000 };
      const body = request.postDataJSON() as { amounts_from?: string; payers_from?: string };
      const from = body.amounts_from ?? body.payers_from ?? "2026-12";
      const months = ["2026-10", "2026-12", "2027-01"].filter((month) => month >= from);
      return reply({ months: months.map((month) => ({ month, ...amounts })) });
    }
    if (path === "properties/imovel/rentals/locacao/month-control") {
      if (method === "PUT") {
        on = true;
        condominiumPayer = (request.postDataJSON() as Schemas["SetPropertyRentalMonthControlBody"]).condominium_fee ?? null;
      }
      return reply({
        rental_version: 1,
        is_on: on,
        is_managed: true,
        has_removed_party: hasRemovedParty,
        can_change: !hasRemovedParty,
        rent_receiver: receiver,
        first_month: "2026-09",
        earliest_month: "2026-01",
        latest_month: "2027-12",
        charged_month: on ? "previous" : null,
        is_charged_month_fixed: changes.length > 0,
        months_to_change_from: ["2026-09", "2026-10", "2026-12", "2027-01"],
        has_condominium_fee: true,
        condominium_fee: on ? condominiumPayer : null,
        has_property_tax: false,
        property_tax: null,
        brokerage_missing_cents: null,
      } satisfies Schemas["PropertyRentalMonthControlDto"]);
    }
    if (path === months) {
      const others = ["2026-10", "2026-09"].map((name) => monthOf(name, { situation: "paid", missing_cents: 0, late_cents: 0, days_late: 0 }));
      return list([monthOf("2026-12", { situation: "due", late_cents: 0, days_late: 0, due_on: "2027-01-10" }), november, ...others]);
    }
    if (path === `${months}/2026-11/changes`) return list(changes);
    if (path === `${months}/2026-11`) return reply(november);
    if (path === `${months}/2026-11/dismissal`) {
      november = monthOf("2026-11", { version: 1, situation: "dismissed", missing_cents: 0, late_cents: 0, days_late: 0, actions: ["undo_dismissal"] });
      return reply(november);
    }
    if (path.startsWith(`${months}/2026-11/records`)) {
      if (method === "DELETE") {
        const id = path.split("/").at(-1);
        changes = changes.map((change) =>
          change.id === id && change.content.type === "record"
            ? { ...change, content: { ...change.content, is_removed: true } }
            : change,
        );
        calculate();
        return reply(november);
      }
      const { action_id, month_version, record } = request.postDataJSON() as Schemas["RecordPropertyRentalMonthBody"];
      const now = happens;
      happens = undefined;
      if (now === "erased") {
        hasRemovedParty = true;
        november = { ...november, actions: [] };
        return refuse(409, { code: "refused", field: null, message: erasedText, reason: "person_erased" });
      }
      if (now === "changed") keep({ kind: "receipt", on: "2026-12-20", amount_cents: 150_000 });
      // As the API: the action comes before the versions.
      if (recorded.has(action_id)) return reply(november);
      if (month_version !== november.version) {
        return refuse(409, { code: "conflict", field: null, message: "O mês mudou.", reason: "month_changed" });
      }
      const isAdvance = record.kind === "transfer" && record.amount_cents > november.to_transfer_cents;
      if (isAdvance && !record.confirms_advance) {
        return refuse(422, { code: "validation_error", field: "confirms_advance", message: "Confirme que adiantou o resto." });
      }
      recorded.add(action_id);
      keep(record);
      if (now === "lost") return route.abort("connectionfailed");
      return reply(november);
    }
    if (path === "properties/rental-months/summary") {
      return reply({
        due_month: url.searchParams.get("due_month")!,
        last_due_month: "2099-01",
        to_receive_cents: 99_999_999_999,
        late_cents: november.late_cents,
        to_transfer_cents: november.to_transfer_cents,
        advanced_cents: 1,
        excess_cents: 1,
        fee_to_receive_cents: 99_999_999_999,
        counts: {
          all: 1,
          late: november.situation === "late" ? 1 : 0,
          to_transfer: 0,
          fee_to_receive: 1,
          to_check: november.is_to_check ? 1 : 0,
        },
      } satisfies Schemas["AccountRentalMonthSummaryDto"]);
    }
    if (path === "properties/rental-months") return list([{ ...about, month: november }]);
    if (path === "properties/rental-month-notices") {
      const isLate = url.searchParams.get("kind") === "late" && november.situation === "late";
      return list(isLate ? [{ ...about, month: november }] : []);
    }
    if (/\/(photos)$/.test(path)) return route.fulfill({ json: { data: [], meta: { version: 1 } } });
    if (["labels", "stages"].includes(path) || /authorizations(\/situation)?$|documents$/.test(path)) return reply([]);
    if (/registry-number$/.test(path)) return reply({ property_version: 1, masked: null });
    if (path === "deals") return route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 }, counts: dealCounts([]) } });
    if (/^(follow-ups|members|contacts)|-notices$|\/(history|changes)$/.test(path)) return list([]);
    return refuse(404, { code: "not_found", message: "Não encontrado" });
  });
}

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  // A new rent starts in the month of today, and the answers of here have the last days of 2026.
  await page.clock.setFixedTime(new Date("2026-12-22T15:00:00Z"));
  await page.goto(path);
}
const address = "/imoveis/imovel?locacao=locacao&mes=2026-11";
const row = (page: Page) => page.getByRole("button", { name: /^Novembro de 2026/ });
const menu = (page: Page) => page.getByRole("navigation", { name: "Principal" });
const month = (page: Page) => page.getByRole("region", { name: "Novembro de 2026", exact: true });

for (const width of [320, 360, 768, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the months of a rental and the rents of the month have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await open(page, address, width, colorScheme);
      await expect(row(page)).toBeFocused();
      await expect(row(page)).toBeInViewport();
      await expectAccessible(page, width);
      await month(page).getByRole("button", { name: /^Mais ações/ }).press("Enter");
      const amounts = month(page).getByRole("button", { name: /^Mudar valores do mês/ });
      await amounts.press("Enter");
      await expect(page.getByRole("dialog", { name: "Mudar valores do mês" })).toBeVisible();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");
      // The focus comes back right after the sheet leaves, and would take the next key with it.
      await expect(amounts).toBeFocused();
      await month(page).getByRole("button", { name: /^Registrar recebimento/ }).press("Enter");
      await expect(page.getByRole("dialog", { name: "Registrar recebimento" })).toBeVisible();
      await expectAccessible(page, width);

      await open(page, "/imoveis/alugueis", width, colorScheme);
      await expect(page.getByRole("link", { name: /Novembro de 2026/ })).toBeVisible();
      // Money out of its place is on sight, with the rest closed.
      await expect(page.getByText("Pago a mais por inquilinos")).toBeVisible();
      await expect(page.getByText("Adiantado por você")).toBeVisible();
      const others = page.getByRole("button", { name: /^Dinheiro dos proprietários/ });
      await expect(others).toHaveAttribute("aria-expanded", "false");
      await expect(others).toContainText("De proprietários com você: R$");
      await expectAccessible(page, width);
      await others.press("Enter");
      await expect(page.getByText("De proprietários com você", { exact: true })).toBeVisible();
      await expectAccessible(page, width);
    });
  }

  test(`the control is turned on by keyboard at ${width}px`, async ({ page }) => {
    await serve(page, { isOn: false });
    await open(page, "/imoveis/imovel", width);
    await openAll(page);
    await page.getByRole("button", { name: "Controlar o mês a mês" }).press("Enter");
    const sheet = page.getByRole("dialog", { name: "Controlar o mês a mês" });
    await sheet.getByRole("button", { name: "Começar controle" }).press("Enter");
    await expect(sheet.getByText("Escolha de qual mês é o aluguel.")).toBeVisible();
    await expectAccessible(page, width);
    await sheet.getByRole("radio", { name: /^De fevereiro/ }).press("Space");
    await sheet.getByRole("radio", { name: /^O inquilino paga direto/ }).press("Space");
    await sheet.getByRole("button", { name: "Começar controle" }).press("Enter");
    await expect(page.getByText("Controle mês a mês ligado.")).toBeVisible();
    await expect(page.getByRole("heading", { name: /^Meses/ })).toBeFocused();
    await expect(row(page)).toBeVisible();
  });
}

for (const width of [320, 360, 1280]) {
  test(`a charge without who pays it leads to the choice by keyboard at ${width}px`, async ({ page }) => {
    await serve(page, { payer: null });
    await open(page, address, width);
    await expect(row(page)).toBeFocused();
    const notice = page.getByText("O condomínio está fora do valor dos meses, porque falta escolher quem paga.");
    await expect(notice).toBeVisible();
    await expectAccessible(page, width);
    await page.getByRole("button", { name: "Escolher quem paga" }).press("Enter");
    const sheet = page.getByRole("dialog", { name: "Ajustar controle" });
    await expect(sheet.getByRole("radio", { name: /^(O inquilino|Vem com)/, checked: true })).toHaveCount(0);
    await sheet.getByRole("radio", { name: /^Vem com o aluguel/ }).press("Space");
    await expect(sheet.getByRole("combobox", { name: /a partir de qual mês/i })).toHaveValue("2026-12");
    await expect(sheet.getByText("Ao salvar, estes meses mudam:")).toBeVisible();
    await expectAccessible(page, width);
    await sheet.getByRole("button", { name: "Salvar" }).press("Enter");
    await expect(page.getByText("Controle ajustado.")).toBeVisible();
    await expect(notice).toBeHidden();
    await expect(page.getByRole("heading", { name: /^Meses/ })).toBeFocused();
  });

  test(`the correction asks who pays a new charge by keyboard at ${width}px`, async ({ page }) => {
    await serve(page, { isFeeOnCharges: true });
    await open(page, address, width);
    await expect(row(page)).toBeFocused();
    await page.getByRole("button", { name: /^Mais ações ?da locação/ }).press("Enter");
    await page.getByRole("button", { name: /^Corrigir/ }).press("Enter");
    const sheet = page.getByRole("dialog", { name: "Corrigir locação" });
    await sheet.getByRole("button", { name: /^Condomínio e IPTU/ }).press("Enter");
    const question = sheet.getByRole("radiogroup", { name: "Quem paga o IPTU?" });
    await expect(question).toBeHidden();
    await sheet.getByLabel("IPTU por mês").fill("100");
    await expect(question).toBeVisible();
    await expect(sheet.getByRole("radiogroup", { name: "Quem paga o condomínio?" })).toBeHidden();
    await sheet.getByRole("button", { name: "Salvar correção" }).press("Enter");
    await expect(sheet.getByText("Escolha quem paga o IPTU.")).toBeVisible();
    const from = sheet.getByRole("combobox", { name: /a partir de qual mês/i });
    await expect(from).toHaveValue("2026-12");
    await expect(sheet.getByText(/^A sua taxa é calculada sobre aluguel, condomínio e IPTU\. Ao salvar, ela passa de R\$ 298,00 por mês para R\$ 308,00 por mês, mesmo quando o inquilino paga direto\.$/)).toBeVisible();
    await expectAccessible(page, width);
    await question.getByRole("radio", { name: /^O inquilino paga direto/ }).press("Space");
    await from.selectOption("2026-10");
    const save = sheet.getByRole("button", { name: "Salvar correção" });
    await save.press("Enter");
    await expect(sheet.getByText("Ao salvar, estes meses mudam:")).toBeInViewport();
    await expect(page.getByText("Locação corrigida.")).toBeHidden();
    await expectAccessible(page, width);
    await save.press("Enter");
    await expect(page.getByText("Locação corrigida.")).toBeVisible();
  });
}

for (const width of [320, 1280]) {
  test(`a month to check says so, and what the contract asks, at ${width}px`, async ({ page }) => {
    await serve(page, {
      month: {
        is_to_check: true,
        received_cents: 10_000,
        missing_cents: 240_000,
        late_cents: 97_143,
        by_contract: {
          amounts: { rent_cents: 107_143, condominium_fee_cents: null, property_tax_cents: null, fee_cents: 10_714 },
          total_cents: 107_143,
          differing: ["rent", "fee"],
        },
      },
    });
    await open(page, "/imoveis/alugueis?mostrar=conferir", width);
    await expect(page.getByRole("radio", { name: /^A conferir \(1\)/ })).toBeChecked();
    await expect(page.getByText(/^Do que o inquilino paga direto .* Dos meses a conferir/)).toBeVisible();
    const link = page.getByRole("link", { name: /Novembro de 2026 A conferir/ });
    await expect(link).toContainText("Em atraso há 12 dias. Faltam R$ 971,43");
    await expectAccessible(page, width);
    await link.press("Enter");
    await expect(row(page)).toBeFocused();
    await expect(row(page)).toContainText("A conferir");
    const changed = month(page).getByText("Pelo contrato, este mês seria R$ 1.071,43. Aqui está R$ 2.500,00.");
    await expect(changed).toBeVisible();
    // What changes how the amount reads comes before the button that records it.
    const receipt = month(page).getByRole("button", { name: /^Registrar recebimento/ });
    expect((await changed.boundingBox())!.y).toBeLessThan((await receipt.boundingBox())!.y);
    const made = month(page).getByRole("button", { name: /^De onde vêm os valores/ });
    await expect(made).toHaveAttribute("aria-expanded", "false");
    await expectAccessible(page, width);
    await made.press("Enter");
    await expect(month(page).getByText("Taxa de administração", { exact: true })).toBeVisible();
    await expectAccessible(page, width);
  });
}

async function registerManaged(page: Page) {
  // The one of the header: the property is only for rent.
  await page.getByRole("button", { name: "Registrar locação" }).first().press("Enter");
  const form = page.getByRole("dialog", { name: "Registrar locação" });
  await form.getByRole("radio", { name: "Residencial" }).press("Space");
  await form.getByLabel("Início").fill("2026-01-01");
  await form.getByRole("radio", { name: "Sem prazo" }).press("Space");
  const next = async (title: string) => {
    // A key press does not wait for it, as a click does: it is disabled for a moment in each new step.
    await expect(form.getByRole("button", { name: "Continuar" })).toBeEnabled();
    await form.getByRole("button", { name: "Continuar" }).press("Enter");
    await expect(form.getByRole("heading", { level: 3, name: title, exact: true })).toBeFocused();
  };
  await next("Pessoas");
  await form.getByLabel("Buscar cliente").fill("Caio");
  await form.getByRole("button", { name: /^Caio Exemplo/ }).press("Enter");
  await next("Valores");
  await form.getByLabel("Dia do vencimento").fill("10");
  await next("Administração");
  await form.getByRole("radio", { name: "Sim", exact: true }).press("Space");
  await form.getByRole("radio", { name: "Passa pela minha conta" }).press("Space");
  await form.getByRole("button", { name: "Registrar locação" }).press("Enter");
  return form;
}

for (const width of [320, 1280]) {
  for (const leaves of [false, true]) {
    test(`the control follows a new rental by keyboard at ${width}px, ${leaves ? "and may wait" : "and starts"}`, async ({ page }) => {
      await serve(page, { hasRental: false, isOn: false });
      await open(page, "/imoveis/imovel", width);
      const form = await registerManaged(page);
      const sheet = page.getByRole("dialog", { name: "Controlar o mês a mês" });
      await expect(sheet.getByText(/^A locação já está salva\./)).toBeVisible();
      await expect(form).toBeHidden();
      await expect.poll(() => sheet.evaluate((element) => element.contains(document.activeElement))).toBe(true);
      await expectAccessible(page, width);
      if (leaves) await page.keyboard.press("Escape");
      else {
        await sheet.getByRole("radio", { name: /^De janeiro/ }).press("Space");
        await sheet.getByRole("radio", { name: /^O inquilino paga direto/ }).press("Space");
        await sheet.getByRole("button", { name: "Começar controle" }).press("Enter");
      }
      await expect(sheet).toBeHidden();
      await expect(page.getByRole("heading", { name: /^Meses/ })).toBeFocused();
      await expect(page.getByRole("button", { name: "Controlar o mês a mês" })).toHaveCount(leaves ? 1 : 0);
      if (!leaves) await expect(row(page)).toBeVisible();
    });
  }
}

for (const width of [320, 1280]) {
  test(`what is late comes before what is of the next weeks, and nothing jumps over it at ${width}px`, async ({ page }) => {
    await serve(page);
    let answer = () => {};
    const late = new Promise<void>((resolve) => (answer = resolve));
    await page.route(/\/api\/properties\/rental-month-notices\?(.*&)?kind=late/, async (route) => {
      await late;
      await route.fallback();
    });
    await page.route("**/api/properties/authorization-notices?*", (route) =>
      route.fulfill({
        json: {
          data: [{ property_id: "p", code: "IM-0001", title, purposes: ["rent"], ends_on: "2026-12-28", has_ended: false, is_urgent: true }],
          meta: { page: 1, per_page: 5, total: 9 },
        },
      }),
    );
    // Without any customer Início does not show the blocks of the day.
    await page.route(/\/api\/contacts\?per_page=1$/, (route) =>
      route.fulfill({ json: { data: [], meta: { page: 1, per_page: 1, total: 1 } } }),
    );
    const authorizations = page.getByRole("region", { name: "Autorizações vencendo ou vencidas (9)" });
    const read = page.waitForResponse("**/api/properties/authorization-notices?*");
    await open(page, "/", width);
    await read;
    await expect(page.getByRole("heading", { name: /^Para hoje/ })).toBeVisible();
    // It waits for the notice that comes before it.
    await expect(authorizations).toBeHidden();
    answer();
    await expect(authorizations).toBeVisible();
    // With nothing to say, they do not come in between.
    await expect(page.getByRole("heading", { name: /^(Negócios parados|Aniversários)/ })).toHaveCount(0);
    const titles = await page.getByRole("heading", { level: 2 }).allTextContents();
    const places = ["Para hoje", "Aluguéis em atraso", "Autorizações vencendo"].map((name) =>
      titles.findIndex((text) => text.startsWith(name)),
    );
    expect(places).not.toContain(-1);
    expect(places).toEqual([...places].sort((a, b) => a - b));
    await expect(authorizations.getByRole("link", { name: "Ver imóveis (mais 8)" })).toBeVisible();
    await expectAccessible(page, width);
  });
}

test("a late month goes from Início to paid and transferred, and a record is removed", async ({ page }) => {
  await serve(page);
  await open(page, "/", 360);
  const notices = page.getByRole("region", { name: "Aluguéis em atraso (1)" });
  await expect(notices).not.toContainText("R$");
  const area = page.getByRole("navigation", { name: "Principal" }).getByRole("link", { name: /^Imóveis/ });
  await expect(area).toHaveAccessibleName(/^Imóveis ?, 1 para ver$/);
  await notices.getByRole("link", { name: title }).press("Enter");
  await expect(row(page)).toBeFocused();

  for (const { amount, left } of [
    { amount: "1.500,00", left: "R$ 1.000,00" },
    { amount: "1.000,00", left: undefined },
  ]) {
    await month(page).getByRole("button", { name: /^Registrar recebimento/ }).press("Enter");
    const sheet = page.getByRole("dialog", { name: "Registrar recebimento" });
    await sheet.getByLabel("Valor", { exact: true }).fill(amount);
    await sheet.getByRole("button", { name: "Salvar recebimento" }).press("Enter");
    await expect(sheet).toBeHidden();
    if (left) await expect(row(page)).toContainText(`Faltam ${left}`);
  }
  await expect(row(page)).toContainText("Pago");
  await expect(area).toHaveAccessibleName("Imóveis");
  await expect(row(page)).toContainText("A repassar: R$ 2.250,00 em 15/12/2026");

  await month(page).getByRole("button", { name: /^Registrar repasse/ }).press("Enter");
  const sheet = page.getByRole("dialog", { name: "Registrar repasse" });
  await expect(sheet.getByRole("radio", { name: longName })).toBeChecked();
  await sheet.getByRole("button", { name: "Salvar repasse" }).press("Enter");
  await expect(sheet).toBeHidden();
  await expect(row(page)).not.toContainText("A repassar");
  const notice = page.locator("[data-sonner-toast]").filter({ hasText: "Repasse registrado." });
  await expect(notice).toContainText("A taxa do mês, R$ 250,00, ficou com você e não vai sozinha para o Financeiro. Se ainda não lançou, lance lá à mão.");
  await notice.getByRole("button", { name: "Fechar" }).press("Enter");
  await expect(notice).toHaveCount(0);

  await month(page).getByRole("button", { name: /^Remover este repasse/ }).press("Enter");
  await page.getByRole("alertdialog").getByRole("button", { name: "Remover" }).press("Enter");
  await expect(row(page)).toContainText("A repassar: R$ 2.250,00");
  const removed = month(page).getByRole("listitem").filter({ hasText: "Removido" });
  await expect(removed).toBeFocused();
});

test("a transfer before the rent asks to confirm it", async ({ page }) => {
  await serve(page);
  await open(page, address, 320);
  await month(page).getByRole("button", { name: /^Registrar repasse/ }).press("Enter");
  const sheet = page.getByRole("dialog", { name: "Registrar repasse" });
  await sheet.getByLabel("Valor", { exact: true }).fill("2.250,00");
  await sheet.getByRole("button", { name: "Salvar repasse" }).press("Enter");
  const tick = sheet.getByRole("checkbox", { name: "Confirmo que adiantei o resto" });
  await expect(tick).toBeFocused();
  await expect(sheet.getByText(/O inquilino ainda não pagou este mês\./)).toBeVisible();
  await expectAccessible(page, 320);
  await tick.press("Space");
  await sheet.getByRole("button", { name: "Salvar repasse" }).press("Enter");
  await expect(row(page)).toContainText("Você adiantou R$ 2.250,00");
});

test("what was paid in excess is returned to the tenant", async ({ page }) => {
  await serve(page, {
    month: {
      situation: "paid",
      received_cents: 300_000,
      missing_cents: 0,
      late_cents: 0,
      excess_cents: 50_000,
      days_late: 0,
      actions: ["receipt", "return", "transfer"],
    },
  });
  await open(page, address, 360);
  await expect(row(page)).toContainText("Pago a mais: R$ 500,00");
  await month(page).getByRole("button", { name: /^Registrar devolução/ }).press("Enter");
  const sheet = page.getByRole("dialog", { name: "Registrar devolução ao inquilino" });
  await expect(sheet.getByLabel("Valor", { exact: true })).toHaveValue("500,00");
  await sheet.getByRole("button", { name: "Salvar devolução" }).press("Enter");
  await expect(page.getByText("Devolução registrada.")).toBeVisible();
  await expect(row(page)).not.toContainText("Pago a mais");
});

test("when the owner receives the rent, only the fee is recorded", async ({ page }) => {
  await serve(page, { receiver: "landlord", month: { landlords: [], actions: ["receipt", "change_amounts", "dismiss"] } });
  await open(page, address, 360);
  await expect(month(page).getByText("Confirme com o proprietário se o aluguel foi pago.")).toBeVisible();
  await month(page).getByRole("button", { name: /^Registrar pagamento/ }).press("Enter");
  await page.getByRole("dialog").getByRole("button", { name: "Salvar pagamento" }).press("Enter");
  await expect(row(page)).toContainText("Taxa a receber: R$ 250,00");
  await expect(page.getByRole("button", { name: /^Registrar repasse/ })).toHaveCount(0);
  await month(page).getByRole("button", { name: /^Registrar taxa/ }).press("Enter");
  await page.getByRole("dialog").getByRole("button", { name: "Salvar taxa" }).press("Enter");
  await expect(row(page)).not.toContainText("Taxa a receber");
  await expect(page.getByText("Ela não vai sozinha para o Financeiro. Se não veio pelo extrato, lance lá.")).toBeVisible();
});

// Types an amount in the sheet of what came in and saves it by keyboard.
async function receive(page: Page, amount: string) {
  await month(page).getByRole("button", { name: /^Registrar recebimento/ }).press("Enter");
  const sheet = page.getByRole("dialog", { name: "Registrar recebimento" });
  await sheet.getByLabel("Valor", { exact: true }).fill(amount);
  const save = sheet.getByRole("button", { name: "Salvar recebimento" });
  await save.press("Enter");
  return { save, sheet };
}

for (const width of [320, 1280]) {
  test(`a month recorded elsewhere meanwhile keeps what was typed at ${width}px`, async ({ page }) => {
    await serve(page, { first: "changed" });
    await open(page, address, width);
    const { save, sheet } = await receive(page, "400,00");
    const notice = sheet.locator("[tabindex='-1']").filter({ hasText: "Este mês mudou. Confira o que falta antes de salvar." });
    await expect(notice.last()).toBeFocused();
    await expect(notice.last()).toBeInViewport();
    await expect(sheet.getByText("Faltam R$ 1.000,00")).toBeVisible();
    await expect(sheet.getByLabel("Valor", { exact: true })).toHaveValue("400,00");
    await expectAccessible(page, width);
    await save.press("Enter");
    await expect(sheet).toBeHidden();
    await expect(row(page)).toContainText("Faltam R$ 600,00");
    await expect(month(page).getByRole("button", { name: /^Registrar recebimento/ })).toBeFocused();
  });

  test(`a record whose answer was lost is checked, and repeating it records nothing twice at ${width}px`, async ({ page }) => {
    await serve(page, { first: "lost" });
    await open(page, address, width);
    const { save, sheet } = await receive(page, "1.000,00");
    await expect(sheet.getByText("Não deu para confirmar se foi salvo. Confira os registros do mês antes de repetir.")).toBeVisible();
    await expectAccessible(page, width);
    await sheet.getByRole("button", { name: "Conferir" }).press("Enter");
    const notice = sheet.locator("[tabindex='-1']").filter({ hasText: "O mês foi atualizado. Confira antes de salvar de novo." });
    await expect(notice.last()).toBeFocused();
    await expect(sheet.getByText("Faltam R$ 1.500,00")).toBeVisible();
    await expect(sheet.getByLabel("Valor", { exact: true })).toHaveValue("1.000,00");
    await save.press("Enter");
    await expect(sheet).toBeHidden();
    await expect(row(page)).toContainText("Faltam R$ 1.500,00");
    await expect(month(page).getByRole("button", { name: /^Remover este recebimento/ })).toHaveCount(1);
  });

  test(`a person anonymized meanwhile leaves the sheet with only a way out at ${width}px`, async ({ page }) => {
    await serve(page, { first: "erased" });
    await open(page, address, width);
    const { save, sheet } = await receive(page, "1.000,00");
    await expect(sheet.getByText(erasedText)).toBeVisible();
    await expect(save).toHaveCount(0);
    await expectAccessible(page, width);
    await sheet.getByRole("button", { name: "Fechar", exact: true }).first().press("Enter");
    await expect(sheet).toBeHidden();
    await expect(page.getByText("Os dados de uma pessoa desta locação foram apagados. Os meses ficam só para leitura.")).toBeVisible();
    await expect(month(page).getByRole("button", { name: /^Registrar/ })).toHaveCount(0);
    await expect(page.getByRole("heading", { name: /^Meses/ })).toBeFocused();
  });
}

test("dismissing a month lands on its row, after the question left with its animation", async ({ page }) => {
  await serve(page);
  await open(page, address, 360);
  await expect(row(page)).toBeFocused();
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await month(page).getByRole("button", { name: /^Mais ações/ }).press("Enter");
  await month(page).getByRole("button", { name: /^Dispensar o mês/ }).press("Enter");
  await page.getByRole("alertdialog").getByRole("button", { name: "Dispensar" }).press("Enter");
  await expect(page.getByRole("alertdialog")).toBeHidden();
  await expect(row(page)).toContainText("Dispensado");
  await expect(row(page)).toBeFocused();
});

const lateTenant = { contact_id: "davi", contact_type: "person" as const, name: longName, whatsapp: "+5562999990002" };
const lateTenants = [lateTenant, { ...lateTenant, contact_id: "lia", name: "Lia Modelo" }];

test("asks the tenants of a late month for the payment at 320px", async ({ page }) => {
  await serve(page, { month: { late_tenants: lateTenants } });
  await open(page, address, 320);
  const links = month(page).getByRole("link", { name: /^Escrever no WhatsApp: / });
  await expect(links).toHaveCount(2);
  await expect(links.first()).toHaveAttribute("href", /^https:\/\/wa\.me\/5562999990002\?text=Ol%C3%A1%2C(\+|%20)Bia(!|%21)/);
  await expect(links.first()).toHaveAccessibleDescription(/^A conversa abre com o texto pronto: leia antes de enviar\./);
  await expectAccessible(page, 320);
});

test("a link to a month that is not there any more says so", async ({ page }) => {
  await serve(page);
  await open(page, "/imoveis/imovel?locacao=locacao&mes=2025-01", 320);
  const notice = page.getByRole("note").filter({ hasText: "O mês deste link não aparece mais nesta locação." });
  await expect(notice).toBeFocused();
  await expect(notice).toBeInViewport();
  await expectAccessible(page, 320);
});

test.describe("with the text of the browser at 200%, at 320px", () => {
  test.beforeEach(({ page }) => largeText(page));

  test("nothing of the months, their forms and the rents of the month is lost", async ({ page }) => {
    const amounts = { rent_cents: 250_000, condominium_fee_cents: 48_000, property_tax_cents: 12_000, fee_cents: 25_000 };
    await serve(page, { month: { late_tenants: lateTenants, amounts } });
    await open(page, address, 320);
    await expect(month(page).getByText(/^A conversa abre com o texto pronto/)).toBeVisible();
    await expectNothingLost(page);
    await month(page).getByRole("button", { name: /^De onde vêm os valores/ }).press("Enter");
    await month(page).getByRole("button", { name: /^Mais ações/ }).press("Enter");
    await expectNothingLost(page);
    for (const [action, submit] of [
      ["Mudar valores do mês", "Salvar valores"],
      ["Registrar recebimento", "Salvar recebimento"],
      ["Registrar repasse", "Salvar repasse"],
    ] as const) {
      await month(page).getByRole("button", { name: new RegExp(`^${action}`) }).press("Enter");
      const sheet = page.getByRole("dialog", { name: action });
      if (action === "Registrar repasse") await expect(sheet.getByText(/^Este mês inclui condomínio e IPTU\./)).toBeVisible();
      await expectNothingLost(page, sheet.getByRole("button", { name: submit }));
      await page.keyboard.press("Escape");
      await expect(sheet).toBeHidden();
    }

    // More is transferred than what came in, and the person sees how to put both right.
    for (const [action, submit, amount] of [
      ["Registrar recebimento", "Salvar recebimento", "1.000,00"],
      ["Registrar repasse", "Salvar repasse", "2.250,00"],
    ] as const) {
      await month(page).getByRole("button", { name: new RegExp(`^${action}`) }).press("Enter");
      const sheet = page.getByRole("dialog", { name: action });
      await sheet.getByLabel("Valor", { exact: true }).fill(amount);
      await sheet.getByRole("button", { name: submit }).press("Enter");
      if (action === "Registrar repasse") {
        const tick = sheet.getByRole("checkbox", { name: "Confirmo que adiantei o resto" });
        await expect(tick).toBeFocused();
        await tick.press("Space");
        await sheet.getByRole("button", { name: submit }).press("Enter");
      }
      await expect(sheet).toBeHidden();
    }
    await expect(row(page)).toContainText("Você adiantou R$ 1.350,00");
    await expect(
      month(page).getByText("Se o proprietário devolver, remova o repasse. Se uma parte ficou com ele, registre de novo só essa parte."),
    ).toBeVisible();
    await expectNothingLost(page, month(page).getByRole("button", { name: /^Remover este repasse/ }));
    const removal = month(page).getByRole("button", { name: /^Remover este recebimento/ });
    await expectInReach(removal);
    await removal.press("Enter");
    const question = page.getByRole("alertdialog", { name: "Remover este recebimento?" });
    await expect(question).toContainText("Se você já lançou a taxa no Financeiro, confira lá também.");
    await expectNothingLost(page, question.getByRole("button", { name: "Remover" }));
    await expectInReach(question.getByRole("button", { name: "Cancelar" }));
    await page.keyboard.press("Escape");
    await expect(question).toBeHidden();

    const contract = page.getByRole("button", { name: /^Dados do contrato/ });
    await expect(contract).toHaveAttribute("aria-expanded", "false");
    await contract.press("Enter");
    await expect(page.getByRole("button", { name: /^Arquivos da locação de / })).toBeVisible();
    await expectNothingLost(page);
    await open(page, "/imoveis/alugueis", 320);
    await expect(page.getByRole("link", { name: /Novembro de 2026/ })).toBeVisible();
    await expect(page.getByText("Pago a mais por inquilinos")).toBeVisible();
    await page.getByRole("button", { name: /^Dinheiro dos proprietários/ }).press("Enter");
    await expectNothingLost(page);
  });

  for (const { receiver, steps, text } of [
    {
      receiver: "broker",
      steps: [["Registrar recebimento", "Salvar recebimento"], ["Registrar repasse", "Salvar repasse"]],
      text: "Repasse registrado.A taxa do mês, R$ 250,00, ficou com você e não vai sozinha para o Financeiro. Se ainda não lançou, lance lá à mão.",
    },
    {
      receiver: "landlord",
      steps: [["Registrar pagamento", "Salvar pagamento"], ["Registrar taxa", "Salvar taxa"]],
      text: "Taxa registrada.Ela não vai sozinha para o Financeiro. Se não veio pelo extrato, lance lá.",
    },
  ] as const) {
    test(`the notice of the fee is read whole and holds nobody, when the rent goes to the ${receiver}`, async ({ page }) => {
      await serve(page, receiver === "landlord" ? { receiver, month: { landlords: [], actions: ["receipt"] } } : {});
      await open(page, address, 320);
      for (const [action, submit] of steps) {
        await month(page).getByRole("button", { name: new RegExp(`^${action}`) }).press("Enter");
        await page.getByRole("dialog").getByRole("button", { name: submit }).press("Enter");
        await expect(page.getByRole("dialog")).toBeHidden();
      }
      const notice = page.locator("[data-sonner-toast]").filter({ hasText: "não vai sozinha" });
      await expect(notice.locator("[data-content]")).toHaveText(text);
      await expect(notice).toBeInViewport({ ratio: 0.99 });
      await expectNothingLost(page);
      const [box, bar] = [(await notice.boundingBox())!, (await menu(page).boundingBox())!];
      expect(box.y + box.height).toBeLessThanOrEqual(bar.y);
      const close = notice.getByRole("button", { name: "Fechar" });
      await expectInReach(close);
      // The page goes on with the notice open.
      await row(page).click({ trial: true });
      await menu(page).getByRole("link", { name: "Início" }).click({ trial: true });
      await close.press("Enter");
      await expect(notice).toHaveCount(0);
    });
  }

  test("the tallest notice stays on the screen: its text scrolls, with the buttons in sight", async ({ page }) => {
    await serve(page, { receiver: "landlord", month: { landlords: [], actions: ["receipt"] } });
    await open(page, address, 320);
    for (const [action, submit] of [["Registrar pagamento", "Salvar pagamento"], ["Registrar taxa", "Salvar taxa"]] as const) {
      await month(page).getByRole("button", { name: new RegExp(`^${action}`) }).press("Enter");
      await page.getByRole("dialog").getByRole("button", { name: submit }).press("Enter");
      await expect(page.getByRole("dialog")).toBeHidden();
    }
    const notice = page.locator("[data-sonner-toast]").filter({ has: page.getByRole("button", { name: "Fechar" }) });
    await expect(notice).toContainText("Taxa registrada.");
    const close = notice.getByRole("button", { name: "Fechar" });
    await expect(close).toHaveCSS("font-size", "24px");
    // The longest texts of the site, of a request to erase that was refused after the person left the page.
    await notice.evaluate((element) => {
      element.querySelector("[data-title]")!.textContent = "Nada foi pedido: uma locação encerrada guarda estes dados.";
      element.querySelector("[data-description]")!.textContent =
        "“Pedir para apagar dados” não foi feito. A resposta chegou depois que você fechou ou saiu da página. É de um cliente que você abriu antes. Veja qual em “Abrir ficha”.";
    });
    await expect(notice).toBeInViewport({ ratio: 0.99 });
    await settled(page);
    const content = notice.locator("[data-content]");
    expect(await content.evaluate((element) => element.scrollHeight > element.clientHeight)).toBe(true);
    const [box, bar, text, button] = await Promise.all([notice, menu(page), content, close].map(async (part) => (await part.boundingBox())!));
    expect(box.y).toBeGreaterThanOrEqual(0);
    expect(box.y + box.height).toBeLessThanOrEqual(bar.y);
    expect(button.y).toBeGreaterThanOrEqual(text.y + text.height);
    expect(button.y + button.height).toBeLessThanOrEqual(box.y + box.height);
    await content.evaluate((element) => element.scrollTo(0, element.scrollHeight));
    expect(await content.evaluate((element) => element.scrollTop)).toBeGreaterThan(0);
  });

  test("the number of late rents and the three parts of Imóveis fit", async ({ page }) => {
    await serve(page, { hasDevelopments: true });
    await page.route("**/api/properties/rental-month-notices?*", (route) =>
      route.fulfill({ json: { data: [], meta: { page: 1, per_page: 5, total: 12 } } }),
    );
    await open(page, "/imoveis/alugueis", 320);
    await expect(menu(page).getByRole("link", { name: /^Imóveis ?, 12 para ver$/ })).toBeVisible();
    const parts = page.getByRole("navigation", { name: "Partes de Imóveis" });
    await expect(parts.getByRole("link")).toHaveText(["Imóveis", "Aluguéis do mês (12), 12 para ver", "Empreendimentos"]);
    await expectNothingLost(page);
    // They scroll in their own place: the text of each one has to fit in it, and to be reached.
    const room = (await parts.boundingBox())!.width;
    for (const part of await parts.getByRole("link").all()) {
      const text = await part.evaluate((link) => {
        const range = document.createRange();
        range.selectNodeContents(link);
        return range.getBoundingClientRect().width;
      });
      expect(text).toBeLessThanOrEqual(room);
      await part.click({ trial: true });
    }
  });

  test("the closed row says what is late, then that the contract is missing, and nothing of it is lost", async ({ page }) => {
    await serve(page);
    await open(page, "/imoveis/imovel", 320);
    const closed = page.getByRole("button", { name: /^Locação 1 mês em atraso · Falta o contrato assinado · Em vigor · / });
    await expect(closed).toHaveAttribute("aria-expanded", "false");
    await expect(page.getByText("1 mês em atraso · Falta o contrato assinado", { exact: true })).toBeVisible();
    await expectNothingLost(page);
  });

  test("nothing of turning the control on is lost", async ({ page }) => {
    await serve(page, { isOn: false });
    await open(page, "/imoveis/imovel", 320);
    await openAll(page);
    await page.getByRole("button", { name: "Controlar o mês a mês" }).press("Enter");
    const sheet = page.getByRole("dialog", { name: "Controlar o mês a mês" });
    await expectNothingLost(page, sheet.getByRole("button", { name: "Começar controle" }));
  });

  test("nothing of the control that opens after a new rental is lost, with why it is there", async ({ page }) => {
    await serve(page, { hasRental: false, isOn: false });
    await open(page, "/imoveis/imovel", 320);
    const form = await registerManaged(page);
    const sheet = page.getByRole("dialog", { name: "Controlar o mês a mês" });
    await expect(sheet.getByText(/^A locação já está salva\. Com o controle, você acompanha o que recebeu/)).toBeVisible();
    await expect(form).toBeHidden();
    await expectNothingLost(page, sheet.getByRole("button", { name: "Começar controle" }));
  });
});

for (const size of middleSizes) {
  test(`the months, their form and the rents of the month are in place at ${size.width}x${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await serve(page);
    await page.goto(address);
    await expect(row(page)).toBeFocused();
    await expectInPlace(page);
    await month(page).getByRole("button", { name: /^Registrar recebimento/ }).press("Enter");
    const form = page.getByRole("dialog", { name: "Registrar recebimento" });
    await expectInPlace(page, form.getByRole("button", { name: "Salvar recebimento" }));
    await page.goto("/imoveis/alugueis");
    await expect(page.getByRole("link", { name: /Novembro de 2026/ })).toBeVisible();
    await expectInPlace(page);
  });
}
