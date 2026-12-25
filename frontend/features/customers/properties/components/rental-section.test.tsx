import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { bia, renderSignedIn } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import type { PropertyOwner } from "../api/use-property";
import type { Rental, RentalChange, RentalProperty, RentalSituation } from "../api/use-rentals";
import { RegisterRental } from "./register-rental";
import { RentalSection } from "./rental-section";

const everything = ["customer:read", "customer:write", "customer:document", "property:read", "property:write"];
const path = "*/api/properties/imovel/rentals";
const caio: PropertyOwner = { contact_id: "caio", name: "Caio Exemplo", whatsapp: "+5562999990001", is_removed: false };
const property: RentalProperty = {
  id: "imovel",
  version: 1,
  purpose: "rent",
  rent_cents: 250_000,
  condominium_fee_cents: 48_000,
  property_tax_cents: 120_000,
  property_tax_period: "yearly",
};
const rental: Rental = {
  id: "locacao",
  version: 3,
  state: "in_force",
  kind: "residential",
  landlords: [{ contact_id: "caio", name: "Caio Exemplo", is_removed: false }],
  tenants: [{ contact_id: "bia", name: "Bia Inventada", is_removed: false }],
  guarantors: [],
  removed_parties: 0,
  starts_on: "2026-01-01",
  term_started_on: "2026-01-01",
  ends_on: null,
  rent_cents: 250_000,
  condominium_fee_cents: null,
  property_tax_cents: null,
  due_day: 5,
  guarantee: null,
  guarantee_ends_on: null,
  adjustment_index: null,
  next_adjustment_on: null,
  last_adjustment: null,
  management: {
    terms: { rent_receiver: "broker", fee_cents: null, fee_percentage: "10", fee_base: "rent", transfer_day: 10 },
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
const page = (data: unknown[]) => ({ data, meta: { page: 1, per_page: 20, total: data.length } });

let owners: PropertyOwner[];
let rentals: Rental[];
let situation: RentalSituation;
let changes: RentalChange[];
let reads: string[];
let sent: { action_id: string | null; body: unknown }[];
let answerToRegister: () => Response;

beforeEach(() => {
  owners = [caio];
  rentals = [];
  situation = { is_rented: false, starts_on: null, ends_on: null };
  changes = [];
  reads = [];
  sent = [];
  answerToRegister = () => {
    rentals = [rental];
    return HttpResponse.json({ data: rental }, { status: 201 });
  };
  server.use(
    http.get("*/api/properties/imovel/*", ({ request }) => void reads.push(new URL(request.url).pathname.split("imovel/")[1])),
    http.get(`${path}/situation`, () => HttpResponse.json({ data: situation })),
    http.get(`${path}/locacao/changes`, () => HttpResponse.json(page(changes))),
    http.get(path, () =>
      HttpResponse.json({
        ...page(rentals),
        can_register: owners.length > 0 && rentals.every(({ state }) => state === "ended"),
      }),
    ),
    http.post(path, async ({ request }) => {
      sent.push({ action_id: new URL(request.url).searchParams.get("action_id"), body: await request.json() });
      return answerToRegister();
    }),
    http.get("*/api/properties/imovel/owners", () => HttpResponse.json({ data: { property_version: 7, owners } })),
    http.get("*/api/contacts", () => HttpResponse.json(page([bia]))),
  );
});

const open = (permissions = everything) =>
  renderSignedIn(
    <>
      <RentalSection id="locacao" title="Locação" property={property} />
      <Toaster />
    </>,
    permissions,
    "individual",
    true,
  );
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const day = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });

async function openSheet() {
  await press("Registrar locação");
  return within(await screen.findByRole("dialog", { name: "Registrar locação" }));
}
type Sheet = Awaited<ReturnType<typeof openSheet>>;
const choose = (sheet: Sheet, name: string) => userEvent.click(sheet.getByRole("radio", { name }));
const save = (sheet: Sheet) => userEvent.click(sheet.getByRole("button", { name: "Registrar locação" }));

async function pickBia(sheet: Sheet) {
  await userEvent.type(sheet.getByLabelText("Buscar cliente"), "Bia");
  await userEvent.click(await sheet.findByRole("button", { name: /Bia Inventada/ }));
}

async function fillRequired(sheet: Sheet) {
  await choose(sheet, "Residencial");
  day("Início", "2026-02-01");
  await choose(sheet, "Sem prazo");
  await pickBia(sheet);
  await userEvent.type(sheet.getByLabelText("Dia do vencimento"), "5");
}

describe("the rental of a property", () => {
  it.each([
    [{ is_rented: false }, "Nenhuma locação em vigor."],
    [{ is_rented: true, starts_on: "2026-01-01", ends_on: "2099-11-30" }, "Alugado até 30/11/2099"],
    [{ is_rented: true, starts_on: "2026-01-01", ends_on: null }, "Alugado, sem prazo"],
    [{ is_rented: true, starts_on: "2099-02-01", ends_on: "2100-01-31" }, "Alugado a partir de 01/02/2099, até 31/01/2100"],
    [{ is_rented: true, starts_on: "2020-01-01", ends_on: "2021-11-30" }, "Alugado. O prazo terminou em 30/11/2021."],
  ])("says to an assistant only that it is rented and until when: %j", async (answer, text) => {
    situation = answer;
    const { client } = open(["customer:read", "customer:write", "property:read", "property:write"]);
    expect(await screen.findByText(text)).toBeInTheDocument();
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(reads).toEqual(["rentals/situation"]);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("shows the whole contract, with no button to register, to who sees documents and cannot write", async () => {
    rentals = [{ ...rental, tenants: [{ contact_id: "bia", name: "Bia Inventada", is_removed: true }], removed_parties: 1 }];
    changes = [
      {
        kind: "adjusted",
        fields: [],
        adjustment: { id: "a", old_rent_cents: 250_000, new_rent_cents: 262_050, percentage: "4.82", starts_on: "2027-01-01" },
        changed_at: "2026-12-20T15:00:00Z",
        changed_by: null,
      },
      { kind: "corrected", fields: ["due_day", "end"], changed_at: "2026-12-19T15:00:00Z", changed_by: { id: "ana", name: "Ana Exemplo" } },
    ];
    open(["customer:read", "customer:document", "property:read"]);
    expect(await screen.findByText("Bia Inventada (cliente removido)")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Caio Exemplo" })).toHaveAttribute("href", "/clientes/caio");
    expect(screen.getByText("Uma pessoa teve os dados apagados.")).toBeInTheDocument();
    expect(screen.getByText("10% do aluguel (R$ 250,00 por mês)")).toBeInTheDocument();
    expect(screen.getByText(/^R\$ 2\.250,00 por mês/)).toBeInTheDocument();
    expect(screen.getByText("Passa pela minha conta")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar locação" })).not.toBeInTheDocument();
    await press(/^Alterações/);
    expect(
      await screen.findByText("Aluguel reajustado: de R$ 2.500,00 para R$ 2.620,50 · 4,82% · a partir de 01/01/2027"),
    ).toBeInTheDocument();
    expect(screen.getByText("Corrigido: dia do vencimento, fim")).toBeInTheDocument();
  });

  it("asks for an owner first", async () => {
    owners = [];
    open();
    expect(await screen.findByText("Nenhuma locação registrada.")).toBeInTheDocument();
    expect(await screen.findByText("Para registrar uma locação, adicione antes um proprietário ao imóvel.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar locação" })).not.toBeInTheDocument();
  });

  it("registers with only what is required, the charges of the property by month, and lands on the title", async () => {
    open();
    const sheet = await openSheet();
    expect(sheet.getByRole("checkbox", { name: "Caio Exemplo" })).toBeChecked();
    await save(sheet);
    for (const text of [
      "Escolha o tipo de locação.",
      "Informe o início.",
      "Escolha se tem prazo.",
      "Inclua pelo menos um inquilino.",
      "Informe o dia do vencimento.",
    ]) {
      expect(await sheet.findByText(text)).toBeInTheDocument();
    }
    expect(sent).toEqual([]);
    await fillRequired(sheet);
    await save(sheet);
    expect(await screen.findByText("Locação registrada.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        action_id: expect.any(String),
        body: {
          property_version: 7,
          terms: {
            kind: "residential",
            landlord_ids: ["caio"],
            tenant_ids: ["bia"],
            guarantor_ids: [],
            starts_on: "2026-02-01",
            ends_on: null,
            has_no_end: true,
            rent_cents: 250_000,
            condominium_fee_cents: 48_000,
            property_tax_cents: 10_000,
            due_day: 5,
            guarantee: null,
            guarantee_ends_on: null,
            adjustment_index: null,
            next_adjustment_on: null,
            management: null,
            brokerage_cents: null,
          },
        },
      },
    ]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Locação" })).toHaveFocus());
  });

  it("asks who receives the rent, and has a day of transfer only when it goes through the account", async () => {
    open();
    const sheet = await openSheet();
    await fillRequired(sheet);
    await userEvent.click(sheet.getByRole("button", { name: /^Administração e comissão/ }));
    await choose(sheet, "Sim");
    await save(sheet);
    expect(await sheet.findByText("Escolha quem recebe o aluguel.")).toBeInTheDocument();
    expect(sheet.queryByLabelText("Dia do repasse (opcional)")).not.toBeInTheDocument();
    await choose(sheet, "Passa pela minha conta");
    await userEvent.type(sheet.getByLabelText("Dia do repasse (opcional)"), "10");
    await choose(sheet, "O inquilino paga direto ao proprietário");
    expect(sheet.queryByLabelText("Dia do repasse (opcional)")).not.toBeInTheDocument();
    await choose(sheet, "Em porcentagem");
    await userEvent.type(sheet.getByLabelText("Taxa por mês em %"), "8,555");
    await save(sheet);
    expect(await sheet.findByText("Use até 2 casas decimais, como 8,5.")).toBeInTheDocument();
    await userEvent.clear(sheet.getByLabelText("Taxa por mês em %"));
    await userEvent.type(sheet.getByLabelText("Taxa por mês em %"), "8,5");
    await choose(sheet, "Aluguel, condomínio e IPTU");
    await save(sheet);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]?.body).toMatchObject({
      terms: {
        management: {
          rent_receiver: "landlord",
          fee_cents: null,
          fee_percentage: "8.5",
          fee_base: "rent_and_charges",
          transfer_day: null,
        },
      },
    });
  });

  it("always asks for the end of a vacation, and sends no adjustment of it", async () => {
    open();
    const sheet = await openSheet();
    await fillRequired(sheet);
    await userEvent.click(sheet.getByRole("button", { name: /^Reajuste/ }));
    await userEvent.type(sheet.getByLabelText("Índice"), "IPCA");
    await choose(sheet, "Temporada");
    expect(sheet.queryByRole("radio", { name: "Sem prazo" })).not.toBeInTheDocument();
    expect(sheet.queryByRole("button", { name: /^Reajuste/ })).not.toBeInTheDocument();
    await save(sheet);
    expect(await sheet.findByText("Informe o fim.")).toBeInTheDocument();
    day("Fim", "2026-04-30");
    await save(sheet);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]?.body).toMatchObject({
      terms: { kind: "vacation", ends_on: "2026-04-30", has_no_end: false, adjustment_index: null },
    });
  });

  it("opens a closed group, with the focus, when the API refuses a field of it", async () => {
    answerToRegister = () =>
      HttpResponse.json(
        { error: { code: "validation_error", field: "next_adjustment_on", message: "Recusado pela API." } },
        { status: 422 },
      );
    open();
    const sheet = await openSheet();
    await fillRequired(sheet);
    expect(sheet.queryByLabelText("Próximo reajuste")).not.toBeInTheDocument();
    await save(sheet);
    expect(await sheet.findByText("Recusado pela API.")).toBeInTheDocument();
    expect(sheet.getByLabelText("Próximo reajuste")).toHaveFocus();
  });

  it("does not take the landlord as the tenant", async () => {
    owners = [caio, { ...caio, contact_id: "bia", name: "Bia Inventada" }];
    open();
    const sheet = await openSheet();
    await pickBia(sheet);
    await userEvent.click(sheet.getByRole("checkbox", { name: "Bia Inventada" }));
    await save(sheet);
    expect(await sheet.findByText("O locador não pode ser também o inquilino.")).toBeInTheDocument();
  });

  it("registers a new customer as the tenant without sending the rental, and does not go on while that is open", async () => {
    const people: unknown[] = [];
    server.use(
      http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [] })),
      http.post("*/api/contacts", async ({ request }) => {
        people.push(await request.json());
        return HttpResponse.json({ data: { id: "davi", name: "Davi Modelo" } }, { status: 201 });
      }),
    );
    open();
    const sheet = await openSheet();
    await userEvent.click(sheet.getByRole("button", { name: "Cadastrar novo cliente" }));
    await waitFor(() => expect(sheet.getByLabelText("Nome")).toHaveFocus());
    await userEvent.type(sheet.getByLabelText("Nome"), "Davi Modelo");
    await save(sheet);
    expect(await sheet.findByText("Termine de cadastrar esta pessoa ou volte para a busca.")).toBeInTheDocument();
    await userEvent.type(sheet.getByLabelText("WhatsApp"), "62999990002{Enter}");
    expect(await sheet.findByRole("button", { name: "Tirar: Davi Modelo" })).toBeInTheDocument();
    expect(people).toEqual([{ name: "Davi Modelo", whatsapp: "+5562999990002", source: null }]);
    expect(sent).toEqual([]);
  });

  it("keeps what was typed when another rental was registered meanwhile", async () => {
    answerToRegister = () => {
      rentals = [rental];
      return HttpResponse.json(
        { error: { code: "refused", field: null, message: "Este imóvel já tem uma locação em vigor." } },
        { status: 409 },
      );
    };
    open();
    const sheet = await openSheet();
    await fillRequired(sheet);
    await save(sheet);
    expect(await sheet.findByText("Este imóvel já tem uma locação em vigor.")).toBeInTheDocument();
    expect(sheet.getByLabelText("Dia do vencimento")).toHaveValue("5");
  });

  it("keeps the ended ones apart and lets another one be registered", async () => {
    rentals = [
      { ...rental, state: "ended", ending: { ended_on: "2026-11-30", reason: "Mudou de cidade", agreed_penalty_cents: null, penalty_cents: null } },
    ];
    open();
    expect(await screen.findByText("Nenhuma locação em vigor.")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Registrar locação" })).toBeInTheDocument();
    expect(screen.queryByText("30/11/2026")).not.toBeInTheDocument();
    await press("Locações anteriores (1)");
    expect(screen.getByText("30/11/2026")).toBeInTheDocument();
    expect(screen.getByText("Mudou de cidade")).toBeInTheDocument();
  });
});

describe("the button in the header", () => {
  const header = (permissions = everything) =>
    renderSignedIn(<RegisterRental property={property} otherwise={<p>Outra coisa</p>} />, permissions, "individual", true);

  it("gives place to the other content without both permissions, and asks for nothing", async () => {
    header(["customer:read", "property:read", "property:write"]);
    expect(screen.getByText("Outra coisa")).toBeInTheDocument();
    await act(async () => {});
    expect(reads).toEqual([]);
  });

  it("gives place to it also with a rental in force", async () => {
    rentals = [rental];
    header();
    expect(await screen.findByText("Outra coisa")).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
});
