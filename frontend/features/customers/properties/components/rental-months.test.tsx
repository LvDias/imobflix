import { onlineManager } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import { businessDate } from "@/components/shared/business-date";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { useSearchParams } from "next/navigation";
import { Activity } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { RecordRows } from "@/components/shared/record-rows";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { loseNetworkIn } from "@/test/network-gone";
import { server } from "@/test/server";
import { toDetail, type MonthControl } from "../api/month-answers";
import type { Rental, RentalProperty } from "../api/use-rentals";
import { RentalSection } from "./rental-section";

vi.mock("next/navigation", async (original) => ({
  ...(await original<typeof import("next/navigation")>()),
  useSearchParams: vi.fn(() => new URLSearchParams()),
}));

type Schemas = components["schemas"];
type Detail = Schemas["PropertyRentalMonthDetailDto"];

const everything = ["customer:read", "customer:write", "customer:document", "property:read", "property:write"];
const rentals = "*/api/properties/imovel/rentals";
const months = `${rentals}/locacao/months`;
const property: RentalProperty = {
  id: "imovel",
  code: "IM-0042",
  version: 1,
  purpose: "rent",
  status: "rented",
  rent_cents: 250_000,
};
const rental: Rental = {
  id: "locacao",
  version: 3,
  state: "in_force",
  kind: "residential",
  landlords: [{ contact_id: "bia", name: "Bia Inventada", is_removed: false }],
  tenants: [],
  guarantors: [],
  removed_parties: 0,
  starts_on: "2026-01-01",
  term_started_on: "2026-01-01",
  ends_on: null,
  rent_cents: 250_000,
  condominium_fee_cents: null,
  property_tax_cents: null,
  due_day: 10,
  guarantee: null,
  guarantee_ends_on: null,
  adjustment_index: null,
  next_adjustment_on: null,
  last_adjustment: null,
  management: {
    terms: { rent_receiver: "broker", fee_cents: null, fee_percentage: "10", fee_base: "rent", transfer_day: 15 },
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
  can_remove: true,
  created_at: "2026-01-01T12:00:00Z",
};
const thisMonth = businessDate().slice(0, 7);
const on: MonthControl = {
  rental_version: 3,
  is_on: true,
  is_managed: true,
  has_removed_party: false,
  can_change: true,
  rent_receiver: "broker",
  first_month: "2026-01",
  earliest_month: "2026-01",
  latest_month: "2028-02",
  charged_month: "previous",
  is_charged_month_fixed: false,
  months_to_change_from: ["2026-01", thisMonth],
  has_condominium_fee: false,
  condominium_fee: null,
  has_property_tax: false,
  property_tax: null,
  brokerage_missing_cents: null,
};
const monthOf = (month: string): Detail => ({
  month,
  version: 0,
  rental_version: 3,
  situation: "due",
  rent_receiver: "broker",
  total_cents: 250_000,
  due_on: "2027-02-10",
  days_late: 0,
  missing_cents: 250_000,
  late_cents: 0,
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
  landlords: [{ contact_id: "bia", name: "Bia Inventada", is_landlord: true, transferred_cents: 0 }],
  late_tenants: null,
  brokerage: null,
  actions: ["receipt", "transfer", "dismiss"],
});
// Newest first, from January of 2027.
const names = Array.from({ length: 14 }, (_, back) => new Date(Date.UTC(2027, -back, 1)).toISOString().slice(0, 7));

let control: MonthControl;
let list: string[];
let detail: Detail;
let reads: string[];
let sent: { path: string; body: unknown }[];
let answerToWrite: () => Response;
let previews: Record<string, unknown>[];
let answerToPreview: () => Response;
const moved = (month: string, changes = {}) => ({
  month,
  old_total_cents: 250_000,
  new_total_cents: 298_000,
  old_fee_cents: 25_000,
  new_fee_cents: 25_000,
  ...changes,
});
const movesOf = (...months: ReturnType<typeof moved>[]) => HttpResponse.json({ data: { months } });

beforeEach(() => {
  control = on;
  list = names;
  detail = monthOf("2027-01");
  reads = [];
  sent = [];
  answerToWrite = () => HttpResponse.json({ data: detail });
  previews = [];
  answerToPreview = () => movesOf();
  vi.mocked(useSearchParams).mockReturnValue(new URLSearchParams() as ReturnType<typeof useSearchParams>);
  const page = (data: unknown[]) => HttpResponse.json({ data, meta: { page: 1, per_page: 20, total: data.length } });
  const write = async ({ request }: { request: Request }) => {
    sent.push({ path: new URL(request.url).pathname.split("locacao/")[1] ?? "", body: await request.json() });
    return answerToWrite();
  };
  server.use(
    http.get("*/api/properties/imovel/*", ({ request }) => void reads.push(new URL(request.url).pathname.split("imovel/")[1]!)),
    http.get("*/api/properties/imovel/owners", () => HttpResponse.json({ data: { property_version: 1, owners: [] } })),
    http.get(rentals, () =>
      HttpResponse.json({ data: [rental], meta: { page: 1, per_page: 20, total: 1 }, can_register: false }),
    ),
    http.get(`${rentals}/locacao/files`, () => HttpResponse.json({ data: [], can_send: true, can_remove: true })),
    http.get(`${rentals}/locacao/month-control`, () => HttpResponse.json({ data: control })),
    http.put(`${rentals}/locacao/month-control`, write),
    ...["month-control", "correction"].map((what) =>
      http.post(`${rentals}/locacao/${what}-previews`, async ({ request }) => {
        previews.push((await request.json()) as Record<string, unknown>);
        return answerToPreview();
      }),
    ),
    http.get(months, ({ request }) => {
      const [number, size] = ["page", "per_page"].map((name) => Number(new URL(request.url).searchParams.get(name)));
      const data = list.slice((number - 1) * size, number * size).map(monthOf);
      return HttpResponse.json({ data, meta: { page: number, per_page: size, total: list.length } });
    }),
    http.get(`${months}/:month`, ({ params }) => HttpResponse.json({ data: { ...detail, month: params.month } })),
    http.get(`${months}/:month/changes`, () => page([])),
    http.post(`${months}/:month/records`, write),
  );
});
afterEach(() => {
  vi.mocked(useSearchParams).mockReset();
});

const open = (permissions = everything, isOn = true) =>
  renderSignedIn(
    <>
      <RentalSection id="locacao" title="Locação" property={property} />
      <Toaster />
    </>,
    permissions,
    "individual",
    true,
    false,
    isOn,
  );
const heading = () => screen.findByRole("heading", { name: /^Meses/ });
const rows = () => screen.queryAllByRole("button", { name: /vence em 10\/02\/2027/ });

it.each([
  [14, "2 ou mais meses em atraso"],
  [12, "2 meses em atraso"],
])("says in the closed row that there may be more months late than the ones read: %i months", async (count, text) => {
  list = names.slice(0, count);
  server.use(
    http.get(months, ({ request }) => {
      const size = Number(new URL(request.url).searchParams.get("per_page"));
      const data = list.slice(0, size).map((month, index) => ({ ...monthOf(month), situation: index < 2 ? "late" : "due" }));
      return HttpResponse.json({ data, meta: { page: 1, per_page: size, total: list.length } });
    }),
  );
  renderSignedIn(
    <RecordRows>
      <RentalSection id="locacao" title="Locação" property={property} />
    </RecordRows>,
    everything,
    "individual",
    true,
    false,
    true,
  );
  expect(await screen.findByRole("button", { name: new RegExp(`^Locação ${text} · Falta o contrato assinado · Em vigor`), expanded: false })).toBeInTheDocument();
});

it("reads the transfer proposed for each landlord, and nothing where the API proposes none", () => {
  const month = { ...monthOf("2027-01"), have_shares_changed: true };
  expect(toDetail("locacao", month)).toMatchObject({ haveSharesChanged: true, landlords: [{ proposed: undefined }] });
  const landlords = month.landlords.map((landlord) => ({ ...landlord, proposed_cents: 38_710 }));
  expect(toDetail("locacao", { ...month, landlords }).landlords).toMatchObject([{ id: "bia", proposed: 38_710 }]);
});

it("reads and shows nothing while the control is off for the account", async () => {
  open(everything, false);
  expect(await screen.findByRole("heading", { name: "Residencial" })).toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: /^Meses/ })).not.toBeInTheDocument();
  expect(reads.filter((path) => path.includes("month"))).toEqual([]);
});

it("turns the control on and lands on the title of the months", async () => {
  control = { ...on, is_on: false, charged_month: null, first_month: "2027-01" };
  answerToWrite = () => {
    control = on;
    return HttpResponse.json({ data: on });
  };
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Controlar o mês a mês" }));
  await userEvent.click(await screen.findByRole("radio", { name: /^De janeiro/ }));
  await userEvent.click(screen.getByRole("button", { name: "Começar controle" }));
  expect(await screen.findByText("Controle mês a mês ligado.")).toBeInTheDocument();
  expect(sent).toEqual([
    {
      path: "month-control",
      body: {
        rental_version: 3,
        first_month: "2027-01",
        charged_month: "previous",
        condominium_fee: null,
        property_tax: null,
        payers_from: null,
      },
    },
  ]);
  await waitFor(async () => expect(await heading()).toHaveFocus());
  expect(await screen.findByRole("button", { name: "Ajustar controle" })).toBeInTheDocument();
});

it("says that a charge of the contract is out of the months until somebody chooses who pays it", async () => {
  control = { ...on, has_condominium_fee: true, has_property_tax: true, property_tax: "tenant" };
  answerToWrite = () => {
    control = { ...control, condominium_fee: "with_rent" };
    return HttpResponse.json({ data: control });
  };
  open();
  const notice = /^O condomínio está fora do valor dos meses, porque falta escolher quem paga\./;
  expect(await screen.findByText(notice)).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Escolher quem paga" }));
  const sheet = within(await screen.findByRole("dialog", { name: "Ajustar controle" }));
  const question = within(sheet.getByRole("radiogroup", { name: "Quem paga o condomínio?" }));
  expect(question.queryByRole("radio", { checked: true })).not.toBeInTheDocument();
  await userEvent.click(question.getByRole("radio", { name: /^Vem com o aluguel/ }));
  await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
  expect(await screen.findByText("Controle ajustado.")).toBeInTheDocument();
  await waitFor(() => expect(screen.queryByText(notice)).not.toBeInTheDocument());
  await waitFor(async () => expect(await heading()).toHaveFocus());
});

type Offer = { permissions?: string[]; now?: Partial<MonthControl>; isSaid: boolean };
it.each<[string, Offer]>([
  ["who only reads", { permissions: everything.filter((permission) => permission !== "property:write"), isSaid: true }],
  ["a rental with somebody anonymized", { now: { has_removed_party: true, can_change: false }, isSaid: false }],
  ["a rental that is not managed any more", { now: { is_managed: false, can_change: false }, isSaid: false }],
])("offers the choice of who pays to nobody else: %s", async (_, { permissions = everything, now = {}, isSaid }) => {
  control = { ...on, has_condominium_fee: true, has_property_tax: true, ...now };
  open(permissions);
  await waitFor(() => expect(rows()).toHaveLength(3));
  expect(screen.queryAllByText(/^O condomínio e o IPTU estão fora do valor dos meses/)).toHaveLength(isSaid ? 1 : 0);
  expect(screen.queryByRole("button", { name: "Escolher quem paga" })).not.toBeInTheDocument();
});

it("only says that it is off to who cannot change it", async () => {
  control = { ...on, is_on: false };
  open(everything.filter((permission) => permission !== "property:write"));
  expect(await screen.findByText("O controle mês a mês não está ligado.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Controlar o mês a mês" })).not.toBeInTheDocument();
});

it("shows three months, and then all, with the focus on the first new one", async () => {
  open();
  await waitFor(() => expect(rows()).toHaveLength(3));
  await userEvent.click(screen.getByRole("button", { name: "Ver todos os meses (14)" }));
  expect(rows()).toHaveLength(12);
  expect(rows()[3]).toHaveFocus();
  await userEvent.click(screen.getByRole("button", { name: "Carregar mais" }));
  await waitFor(() => expect(rows()).toHaveLength(14));
});

it("opens the month of the address, even one that is not among the first, and lands on it", async () => {
  const address = new URLSearchParams({ locacao: "locacao", mes: names[13]! });
  vi.mocked(useSearchParams).mockReturnValue(address as ReturnType<typeof useSearchParams>);
  open();
  const row = await screen.findByRole("button", { name: /^Dezembro de 2025/ });
  await waitFor(() => expect(row).toHaveFocus());
  expect(row).toHaveAttribute("aria-expanded", "true");
});

it("says when the first month appears", async () => {
  control = { ...on, first_month: "2027-03" };
  list = [];
  open();
  expect(
    await screen.findByText("O primeiro mês é março de 2027. Ele aparece aqui um mês antes."),
  ).toBeInTheDocument();
});

it("fails alone, with the contract still on the screen", async () => {
  server.use(http.get(`${rentals}/locacao/month-control`, () => new HttpResponse(null, { status: 400 })));
  open();
  expect(await screen.findByText("Não foi possível carregar os meses.")).toBeInTheDocument();
  expect(screen.getByText("Dia do vencimento")).toBeInTheDocument();
});

it("records what came in, with the versions that were on the screen, and goes back to the button", async () => {
  open();
  await userEvent.click((await screen.findAllByRole("button", { name: /^Janeiro de 2027/ }))[0]!);
  const button = await screen.findByRole("button", { name: /^Registrar recebimento/ });
  await userEvent.click(button);
  await userEvent.click(await screen.findByRole("button", { name: "Salvar recebimento" }));
  expect(await screen.findByText("Recebimento registrado.")).toBeInTheDocument();
  expect(sent).toEqual([
    {
      path: "months/2027-01/records",
      body: {
        action_id: expect.any(String),
        rental_version: 3,
        month_version: 0,
        record: { kind: "receipt", on: expect.any(String), amount_cents: 250_000, late_charges_cents: 0 },
      },
    },
  ]);
  await waitFor(() => expect(button).toHaveFocus());
});

it("says that a record may have been saved without waiting for the network to come back", async () => {
  answerToWrite = () => HttpResponse.error();
  const { client } = open();
  await userEvent.click((await screen.findAllByRole("button", { name: /^Janeiro de 2027/ }))[0]!);
  await userEvent.click(await screen.findByRole("button", { name: /^Registrar recebimento/ }));
  const sheet = within(await screen.findByRole("dialog", { name: "Registrar recebimento" }));
  loseNetworkIn(client, rentals);
  await userEvent.click(sheet.getByRole("button", { name: "Salvar recebimento" }));
  expect(await sheet.findByText(/^Não deu para confirmar se foi salvo\./)).toBeInTheDocument();
  expect(onlineManager.isOnline()).toBe(false);
  expect(sheet.getByRole("button", { name: "Salvar recebimento" })).toHaveAttribute("aria-disabled", "false");
});

it("shows what somebody else recorded meanwhile and sends the new version, with what was typed kept", async () => {
  answerToWrite = () => {
    detail = { ...detail, version: 1, missing_cents: 100_000 };
    answerToWrite = () => HttpResponse.json({ data: detail });
  previews = [];
  answerToPreview = () => movesOf();
    const error = { code: "conflict", field: null, message: "Este mês mudou.", reason: "month_changed" };
    return HttpResponse.json({ error }, { status: 409 });
  };
  open();
  await userEvent.click((await screen.findAllByRole("button", { name: /^Janeiro de 2027/ }))[0]!);
  await userEvent.click(await screen.findByRole("button", { name: /^Registrar recebimento/ }));
  const sheet = within(await screen.findByRole("dialog", { name: "Registrar recebimento" }));
  await userEvent.click(sheet.getByLabelText("Valor"));
  await userEvent.keyboard("400");
  await userEvent.click(sheet.getByRole("button", { name: "Salvar recebimento" }));
  expect(await sheet.findByText("Este mês mudou. Confira o que falta antes de salvar.")).toBeInTheDocument();
  expect(sheet.getByText("Faltam R$ 1.000,00")).toBeInTheDocument();
  expect(sheet.getByLabelText("Valor")).toHaveValue("400,00");
  await userEvent.click(sheet.getByRole("button", { name: "Salvar recebimento" }));
  await waitFor(() => expect(sent).toHaveLength(2));
  expect(sent[1]?.body).toMatchObject({ month_version: 1, record: { amount_cents: 40_000 } });
});

it("has no button for who only reads, nor after somebody was anonymized", async () => {
  control = { ...on, has_removed_party: true, can_change: false };
  detail = { ...detail, actions: [] };
  open();
  expect(await screen.findByText(/Os meses ficam só para leitura\./)).toBeInTheDocument();
  await userEvent.click((await screen.findAllByRole("button", { name: /^Janeiro de 2027/ }))[0]!);
  expect(await screen.findByText("Falta receber")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /^Registrar/ })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Ajustar controle" })).not.toBeInTheDocument();
});

it("reads the months again when the rental changes", async () => {
  const { client } = open();
  await waitFor(() => expect(rows()).toHaveLength(3));
  list = names.slice(0, 2);
  await act(() => client.invalidateQueries({ queryKey: ["customers", "property-rentals"] }));
  await waitFor(() => expect(rows()).toHaveLength(2));
});

it("says in the question why a rental with a record stays, with only a way out", async () => {
  const message = "Esta locação tem pagamentos registrados. Remova os registros antes.";
  server.use(
    http.delete(`${rentals}/locacao`, () =>
      HttpResponse.json({ error: { code: "refused", field: null, message, reason: "has_records" } }, { status: 409 }),
    ),
  );
  open([...everything, "property:manage"]);
  await userEvent.click(await screen.findByRole("button", { name: /^Mais ações ?da locação/ }));
  const button = screen.getByRole("button", { name: /^Excluir registro/ });
  await userEvent.click(button);
  const question = within(await screen.findByRole("alertdialog", { name: "Excluir o registro desta locação?" }));
  await userEvent.click(question.getByRole("button", { name: "Excluir registro" }));
  expect(await question.findByText(message)).toHaveFocus();
  expect(question.getAllByRole("button").map(({ textContent }) => textContent)).toEqual(["Fechar"]);
  await userEvent.click(question.getByRole("button", { name: "Fechar" }));
  await waitFor(() => expect(button).toHaveFocus());
});

it("says in the correction that the months with a record stay, once something of them changes", async () => {
  const text = "Os meses que já têm registro não mudam.";
  open();
  await userEvent.click(await screen.findByRole("button", { name: /^Mais ações ?da locação/ }));
  await userEvent.click(screen.getByRole("button", { name: /^Corrigir/ }));
  const sheet = within(await screen.findByRole("dialog", { name: "Corrigir locação" }));
  await userEvent.click(sheet.getByRole("button", { name: /^Valores/ }));
  const day = sheet.getByLabelText("Dia do vencimento");
  expect(sheet.queryByText(text)).not.toBeInTheDocument();
  await userEvent.clear(day);
  await userEvent.type(day, "15");
  expect(await sheet.findByText(text)).toBeInTheDocument();
  await userEvent.clear(day);
  await userEvent.type(day, "10");
  expect(sheet.queryByText(text)).not.toBeInTheDocument();
});

async function openCharges(change: Partial<typeof rental> = {}) {
  const tenants = [{ contact_id: "caio", name: "Caio Exemplo", is_removed: false }];
  server.use(
    http.get(rentals, () =>
      HttpResponse.json({ data: [{ ...rental, tenants, ...change }], meta: { page: 1, per_page: 20, total: 1 }, can_register: false }),
    ),
  );
  open();
  await userEvent.click(await screen.findByRole("button", { name: /^Mais ações ?da locação/ }));
  await userEvent.click(screen.getByRole("button", { name: /^Corrigir/ }));
  const sheet = within(await screen.findByRole("dialog", { name: "Corrigir locação" }));
  await userEvent.click(sheet.getByRole("button", { name: /^Condomínio e IPTU/ }));
  return sheet;
}
const correction = (answers: (() => Response)[]) =>
  server.use(
    http.put(`${rentals}/locacao`, async ({ request }) => {
      sent.push({ path: "", body: await request.json() });
      return answers.shift()?.() ?? HttpResponse.json({ data: rental });
    }),
  );
const saveCorrection = () => userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

it("asks in the correction who pays each new charge, with nothing chosen, and sends it", async () => {
  correction([]);
  const sheet = await openCharges();
  const question = () => sheet.queryByRole("radiogroup", { name: "Quem paga o condomínio?" });
  expect(question()).not.toBeInTheDocument();
  await userEvent.type(sheet.getByLabelText("Condomínio por mês"), "480");
  expect(question()).toBeInTheDocument();
  expect(within(question()!).queryByRole("radio", { checked: true })).not.toBeInTheDocument();
  expect(sheet.queryByRole("radiogroup", { name: "Quem paga o IPTU?" })).not.toBeInTheDocument();
  expect(sheet.getByText("Os meses que já têm registro não mudam.")).toBeInTheDocument();
  await saveCorrection();
  expect(await sheet.findByText("Escolha quem paga o condomínio.")).toBeInTheDocument();
  expect(sent).toEqual([]);
  await userEvent.click(sheet.getByRole("radio", { name: /^Vem com o aluguel/ }));
  await saveCorrection();
  expect(await screen.findByText("Locação corrigida.")).toBeInTheDocument();
  expect(sent).toMatchObject([
    { body: { terms: { condominium_fee_cents: 48_000 }, condominium_fee_payer: "with_rent", property_tax_payer: null } },
  ]);
});

it("shows the new fee before saving, also when the tenant pays the charge", async () => {
  correction([]);
  const terms = { ...rental.management!.terms, fee_base: "rent_and_charges" as const };
  const sheet = await openCharges({ management: { ...rental.management!, terms } });
  const text = /^A sua taxa é calculada sobre aluguel, condomínio e IPTU\./;
  expect(sheet.queryByText(text)).not.toBeInTheDocument();
  await userEvent.type(sheet.getByLabelText("Condomínio por mês"), "480");
  await userEvent.click(sheet.getByRole("radio", { name: /^O inquilino paga direto/ }));
  expect(sheet.getByText(text).textContent).toContain("passa de R$ 250,00 por mês para R$ 298,00 por mês, mesmo quando o inquilino paga direto.");
  await userEvent.clear(sheet.getByLabelText("Condomínio por mês"));
  expect(sheet.queryByText(text)).not.toBeInTheDocument();
});

it("says nothing of the fee when it is only on the rent", async () => {
  const sheet = await openCharges();
  await userEvent.type(sheet.getByLabelText("Condomínio por mês"), "480");
  expect(sheet.queryByText(/^A sua taxa/)).not.toBeInTheDocument();
});

it("does not ask who pays in a rental that is not managed any more", async () => {
  correction([]);
  const sheet = await openCharges({ management: null });
  await userEvent.type(sheet.getByLabelText("Condomínio por mês"), "480");
  expect(sheet.queryByRole("radiogroup", { name: "Quem paga o condomínio?" })).not.toBeInTheDocument();
  await saveCorrection();
  expect(await screen.findByText("Locação corrigida.")).toBeInTheDocument();
  expect(sent).toMatchObject([{ body: { condominium_fee_payer: null, terms: { management: null } } }]);
});

it("forgets the answer when the same correction stops managing the rental", async () => {
  correction([]);
  const sheet = await openCharges();
  await userEvent.type(sheet.getByLabelText("Condomínio por mês"), "480");
  await userEvent.click(sheet.getByRole("radio", { name: /^Vem com o aluguel/ }));
  await userEvent.click(sheet.getByRole("button", { name: /^Administração/ }));
  await userEvent.click(within(sheet.getByRole("radiogroup", { name: "Você administra este aluguel?" })).getByRole("radio", { name: "Não" }));
  await saveCorrection();
  expect(await screen.findByText("Locação corrigida.")).toBeInTheDocument();
  expect(sent).toMatchObject([{ body: { condominium_fee_payer: null, terms: { management: null } } }]);
});

it("does not ask who pays while the control is off, unless the API does", async () => {
  control = { ...on, is_on: false };
  const error = { code: "validation_error", field: "property_tax_payer", message: "Escolha quem paga o IPTU." };
  correction([() => HttpResponse.json({ error }, { status: 422 })]);
  const sheet = await openCharges();
  await userEvent.type(sheet.getByLabelText("IPTU por mês"), "100");
  expect(sheet.queryByRole("radiogroup", { name: "Quem paga o IPTU?" })).not.toBeInTheDocument();
  await saveCorrection();
  expect(await sheet.findByText("Escolha quem paga o IPTU.")).toBeInTheDocument();
  await userEvent.click(sheet.getByRole("radio", { name: /^O inquilino paga direto/ }));
  await saveCorrection();
  expect(await screen.findByText("Locação corrigida.")).toBeInTheDocument();
  expect(sent).toMatchObject([
    { body: { condominium_fee_payer: null, property_tax_payer: null } },
    { body: { condominium_fee_payer: null, property_tax_payer: "tenant" } },
  ]);
});

it("asks from which month a corrected amount counts, and shows the months that change before saving", async () => {
  correction([]);
  answerToPreview = () =>
    movesOf(...["2026-01", "2026-02", "2026-03"].map((month) => moved(month, { new_fee_cents: 29_800 })), moved("2026-05"));
  const sheet = await openCharges();
  const month = () => sheet.queryByLabelText("O valor novo conta a partir de qual mês?");
  expect(month()).not.toBeInTheDocument();
  await userEvent.type(sheet.getByLabelText("Condomínio por mês"), "480");
  expect(month()).toHaveValue(thisMonth);
  expect(within(month()!).getAllByRole("option").map(({ textContent }) => textContent)).toEqual([
    expect.stringMatching(/ \(mês atual\)$/),
    "Janeiro de 2026",
  ]);
  expect(previews).toEqual([]);
  await userEvent.selectOptions(month()!, "2026-01");
  await userEvent.click(sheet.getByRole("radio", { name: /^Vem com o aluguel/ }));
  // Without having seen them, saving only shows them.
  await saveCorrection();
  const list = within((await sheet.findByText("Ao salvar, estes meses mudam:")).parentElement!);
  expect(list.getAllByRole("listitem").map((item) => [...item.children].map(({ textContent }) => textContent))).toEqual([
    ["De janeiro de 2026 a março de 2026 (3 meses)", "Valor do mês: de R$ 2.500,00 para R$ 2.980,00", "Sua taxa: de R$ 250,00 para R$ 298,00"],
    ["Maio de 2026", "Valor do mês: de R$ 2.500,00 para R$ 2.980,00"],
  ]);
  expect(sent).toEqual([]);
  await saveCorrection();
  expect(await screen.findByText("Locação corrigida.")).toBeInTheDocument();
  expect(sent).toMatchObject([{ body: { condominium_fee_payer: "with_rent", amounts_from: "2026-01" } }]);
  expect(previews.at(-1)).toEqual(sent[0].body);
});

it("saves nothing while the months that change could not be calculated", async () => {
  correction([]);
  answerToPreview = () => new HttpResponse(null, { status: 500 });
  const sheet = await openCharges();
  await userEvent.type(sheet.getByLabelText("Condomínio por mês"), "480");
  await userEvent.click(sheet.getByRole("radio", { name: /^Vem com o aluguel/ }));
  await saveCorrection();
  expect(await sheet.findByText("Não foi possível calcular os meses que mudam. Nada foi salvo.", {}, { timeout: 5000 })).toBeInTheDocument();
  expect(sent).toEqual([]);
  answerToPreview = () => movesOf();
  await userEvent.click(sheet.getByRole("button", { name: "Calcular de novo" }));
  expect(await sheet.findByText("Nenhum mês muda ao salvar.")).toBeInTheDocument();
  await saveCorrection();
  expect(await screen.findByText("Locação corrigida.")).toBeInTheDocument();
});

it("asks from which month another answer to who pays counts", async () => {
  control = { ...on, has_condominium_fee: true, condominium_fee: "with_rent" };
  answerToWrite = () => HttpResponse.json({ data: control });
  answerToPreview = () => movesOf(moved(thisMonth, { old_total_cents: 298_000, new_total_cents: 250_000 }));
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Ajustar controle" }));
  const sheet = within(await screen.findByRole("dialog", { name: "Ajustar controle" }));
  const month = () => sheet.queryByLabelText("Quem paga muda a partir de qual mês?");
  expect(month()).not.toBeInTheDocument();
  await userEvent.click(sheet.getByRole("radio", { name: /^O inquilino paga direto/ }));
  expect(month()).toHaveValue(thisMonth);
  expect(await sheet.findByText("Valor do mês: de R$ 2.980,00 para R$ 2.500,00")).toBeInTheDocument();
  await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
  expect(await screen.findByText("Controle ajustado.")).toBeInTheDocument();
  expect(sent).toMatchObject([{ path: "month-control", body: { condominium_fee: "tenant", payers_from: thisMonth } }]);
  expect(previews).toEqual([sent[0].body]);
});

it("says where the last months are after the rental ended", async () => {
  server.use(
    http.get(rentals, () => {
      const ending = { ended_on: "2027-02-12", reason: null, agreed_penalty_cents: null, penalty_cents: null };
      const ended = { ...rental, state: "ended", ending, can_end: false, can_undo_ending: true };
      return HttpResponse.json({ data: [ended], meta: { page: 1, per_page: 20, total: 1 }, can_register: false });
    }),
  );
  open();
  expect(
    await screen.findByText("Os meses até 12/02/2027 continuam em Locações anteriores para você completar."),
  ).toBeInTheDocument();
});

it("closes to the months when the control was turned on elsewhere", async () => {
  control = { ...on, is_on: false, charged_month: null };
  answerToWrite = () => {
    control = on;
    const error = { code: "conflict", field: null, message: "A locação mudou.", reason: "month_changed" };
    return HttpResponse.json({ error }, { status: 409 });
  };
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Controlar o mês a mês" }));
  await userEvent.click(await screen.findByRole("radio", { name: /^De janeiro/ }));
  await userEvent.click(screen.getByRole("button", { name: "Começar controle" }));
  const reload = await screen.findByRole("button", { name: "Recarregar" });
  // The refusal read the control again, and the sheet is still the one that was opened.
  expect(screen.getByRole("dialog", { name: "Controlar o mês a mês" })).toBeInTheDocument();
  await userEvent.click(reload);
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  await waitFor(async () => expect(await heading()).toHaveFocus());
  await waitFor(() => expect(rows()).toHaveLength(3));
});

const goTo = (locacao: string, mes: string) =>
  vi.mocked(useSearchParams).mockReturnValue(
    new URLSearchParams({ locacao, mes }) as ReturnType<typeof useSearchParams>,
  );

it("reaches an old month of the address in one reading", async () => {
  list = Array.from({ length: 62 }, (_, back) => new Date(Date.UTC(2027, -back, 1)).toISOString().slice(0, 7));
  goTo("locacao", "2022-01");
  open();
  const row = await screen.findByRole("button", { name: /^Janeiro de 2022/ });
  await waitFor(() => expect(row).toHaveFocus());
  expect(reads.filter((read) => read === "rentals/locacao/months")).toHaveLength(1);
});

it("says that the month of the address is not there, after looking in every page", async () => {
  goTo("locacao", "2019-01");
  open();
  const notice = (await screen.findByText("O mês deste link não aparece mais nesta locação.")).closest("[role=note]");
  expect(notice).toHaveFocus();
  expect(rows()).toHaveLength(3);
});

it("says nothing when the month of the address leaves after it was shown", async () => {
  goTo("locacao", names[0]!);
  const { client } = open();
  await waitFor(() => expect(rows()[0]).toHaveFocus());
  list = names.slice(1);
  await act(() => client.invalidateQueries({ queryKey: ["customers", "property-rentals"] }));
  await waitFor(() => expect(screen.queryByRole("button", { name: /^Janeiro de 2027/ })).not.toBeInTheDocument());
  expect(screen.queryByText(/deste link/)).not.toBeInTheDocument();
});

it.each([
  ["is not in the property", 1, "A locação deste link não está mais neste imóvel."],
  [
    "is on a later page",
    21,
    "A locação deste link é mais antiga. Em Locações anteriores, toque em Carregar mais.",
  ],
])("says that the rental of the address %s", async (_, total, text) => {
  const ended = { ...rental, id: "outra", state: "ended", can_end: false };
  server.use(
    http.get(rentals, () =>
      HttpResponse.json({ data: [ended], meta: { page: 1, per_page: 20, total }, can_register: false }),
    ),
    http.get(`${rentals}/outra/files`, () => HttpResponse.json({ data: [], can_send: true, can_remove: true })),
    http.get(`${rentals}/outra/month-control`, () => HttpResponse.json({ data: { ...on, is_on: false } })),
  );
  goTo("locacao", "2027-01");
  open();
  expect((await screen.findByText(text)).closest("[role=note]")).toHaveFocus();
  expect(screen.queryAllByRole("button", { name: "Carregar mais" })).toHaveLength(total > 1 ? 1 : 0);
});

async function typeReceipt() {
  await userEvent.click((await screen.findAllByRole("button", { name: /^Janeiro de 2027/ }))[0]!);
  await userEvent.click(await screen.findByRole("button", { name: /^Registrar recebimento/ }));
  const sheet = within(await screen.findByRole("dialog", { name: "Registrar recebimento" }));
  await userEvent.click(sheet.getByLabelText("Valor"));
  await userEvent.keyboard("400");
}

it("does not read the month again to open a sheet of it", async () => {
  open();
  await typeReceipt();
  await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
  expect(reads.filter((path) => path.endsWith("/months/2027-01"))).toHaveLength(1);
});

it("closes the sheet of a month, and says that the text is gone, without the documents any more", async () => {
  const { client } = open();
  await typeReceipt();
  const permissions = everything.filter((permission) => permission !== "customer:document");
  await act(async () => {
    client.setQueryData(currentUserKey, (user: { workspace: object } | undefined) =>
      user && { ...user, workspace: { ...user.workspace, permissions } },
    );
  });
  const lost = "Você não tem mais acesso aos documentos. O que você digitou não foi salvo.";
  expect(await screen.findByText(lost)).toBeInTheDocument();
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});

it("keeps for an hour what the sheets of the months need, with what was typed", async () => {
  const page = (mode: "visible" | "hidden") => (
    <Activity mode={mode}>
      <RentalSection id="locacao" title="Locação" property={property} />
    </Activity>
  );
  const { client, rerender } = renderSignedIn(page("visible"), everything, "individual", true, false, true);
  await typeReceipt();
  const kept = client.getQueryCache().findAll({ queryKey: ["customers", "property-rentals", "imovel", "months"] });
  // Without a month chosen, the reading of the sheet is never made.
  const hourly = kept.filter(({ queryKey, state }) => queryKey[5] !== "changes" && state.data);
  expect(hourly.map(({ queryKey }) => queryKey[5]).sort()).toEqual(["control", "list", "month"]);
  for (const { gcTime } of hourly) expect(gcTime).toBe(60 * 60 * 1000);
  // Only jsdom says that a hidden field lost the focus, when the form no longer knows it: leaves it before.
  await userEvent.tab();
  rerender(page("hidden"));
  await new Promise((resolve) => setTimeout(resolve, 20));
  rerender(page("visible"));
  const sheet = within(await screen.findByRole("dialog", { name: "Registrar recebimento" }));
  expect(sheet.getByLabelText("Valor")).toHaveValue("400,00");
});

it("takes the focus to the notice of an old link only once, and not again on the way back", async () => {
  list = names.slice(0, 2);
  const address = new URLSearchParams({ locacao: "locacao", mes: "2020-01" });
  vi.mocked(useSearchParams).mockReturnValue(address as ReturnType<typeof useSearchParams>);
  const page = (mode: "visible" | "hidden") => (
    <>
      <button>Outro lugar</button>
      <Activity mode={mode}>
        <RentalSection id="locacao" title="Locação" property={property} />
      </Activity>
    </>
  );
  const { rerender } = renderSignedIn(page("visible"), everything, "individual", true, false, true);
  const text = "O mês deste link não aparece mais nesta locação.";
  await waitFor(() => expect(screen.getByText(text).closest("[role=note]")).toHaveFocus());
  rerender(page("hidden"));
  const other = screen.getByRole("button", { name: "Outro lugar" });
  other.focus();
  rerender(page("visible"));
  expect(await screen.findByText(text)).toBeVisible();
  expect(other).toHaveFocus();
});
