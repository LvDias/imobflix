import { File as NodeFile } from "node:buffer";
import { onlineManager } from "@tanstack/react-query";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { bia, renderSignedIn } from "@/features/customers/shared/components/test-support";
import { currentUserKey } from "@/lib/session";
import { loseNetworkIn } from "@/test/network-gone";
import { server } from "@/test/server";
import "@/test/nothing-seen";
import type { MonthControl } from "../api/month-answers";
import type { PropertyOwner } from "../api/use-property";
import type { Rental, RentalChange, RentalProperty, RentalSituation } from "../api/use-rentals";
import { OwnersSection } from "./owners-section";
import { RegisterRental } from "./register-rental";
import { RentalEndAlert } from "./rental-end-alert";
import { RentalSection } from "./rental-section";
import { RentalStep } from "./rental-step";

const everything = ["customer:read", "customer:write", "customer:document", "property:read", "property:write"];
const path = "*/api/properties/imovel/rentals";
const caio: PropertyOwner = { contact_id: "caio", name: "Caio Exemplo", whatsapp: "+5562999990001", is_removed: false };
const property: RentalProperty = {
  id: "imovel",
  code: "IM-0042",
  version: 1,
  purpose: "rent",
  status: "rented",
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
let written: { method: string; path: string; body: unknown }[];
let answerToWrite: () => Response;

beforeEach(() => {
  owners = [caio];
  rentals = [];
  situation = { is_rented: false, starts_on: null, ends_on: null };
  changes = [];
  reads = [];
  sent = [];
  written = [];
  answerToWrite = () => HttpResponse.json({ data: rental });
  answerToRegister = () => {
    rentals = [rental];
    return HttpResponse.json({ data: rental }, { status: 201 });
  };
  server.use(
    http.get("*/api/properties/imovel/*", ({ request }) => void reads.push(new URL(request.url).pathname.split("imovel/")[1])),
    http.get(`${path}/situation`, () => HttpResponse.json({ data: situation })),
    http.get(`${path}/:rental/files`, () => HttpResponse.json({ data: [], can_send: true, can_remove: true })),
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
    ...[http.put, http.post, http.delete].map((method) =>
      method(`${path}/locacao*`, async ({ request }) => {
        const { pathname, search } = new URL(request.url);
        const body = request.method === "DELETE" ? null : await request.json();
        written.push({ method: request.method, path: pathname.split("rentals/")[1] + search, body });
        return answerToWrite();
      }),
    ),
    http.get("*/api/properties/imovel/owners", () => HttpResponse.json({ data: { property_version: 7, owners } })),
    http.get("*/api/contacts", () => HttpResponse.json(page([bia]))),
  );
});

const open = (
  permissions = everything,
  listing?: RentalProperty["listing"],
  purpose = property.purpose,
  hasMonths = false,
) =>
  renderSignedIn(
    <main tabIndex={-1}>
      <RentalSection id="locacao" title="Locação" property={{ ...property, listing, purpose }} />
      <Toaster />
    </main>,
    permissions,
    listing ? "agency" : "individual",
    true,
    false,
    hasMonths,
  );
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
// The next step is at sight, and the others behind this button.
async function pressMore(name: RegExp) {
  const more = await screen.findByRole("button", { name: /^Mais ações/ });
  if (more.getAttribute("aria-expanded") === "false") await userEvent.click(more);
  await press(name);
}
const day = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });

async function openSheet() {
  await press("Registrar locação");
  return within(await screen.findByRole("dialog", { name: "Registrar locação" }));
}
type Sheet = Awaited<ReturnType<typeof openSheet>>;
const choose = (sheet: Sheet, name: string) => userEvent.click(sheet.getByRole("radio", { name }));
// The main button of a step waits for a moment, against a double press.
async function pressReady(sheet: Sheet, name: string) {
  await waitFor(() => expect(sheet.getByRole("button", { name })).toBeEnabled());
  await userEvent.click(sheet.getByRole("button", { name }));
}
const goOn = (sheet: Sheet) => pressReady(sheet, "Continuar");
const save = (sheet: Sheet) => pressReady(sheet, "Registrar locação");

async function pickBia(sheet: Sheet) {
  await userEvent.type(sheet.getByLabelText("Buscar cliente"), "Bia");
  await userEvent.click(await sheet.findByRole("button", { name: /Bia Inventada/ }));
}

const next = async (sheet: Sheet, title: string) => {
  await goOn(sheet);
  await waitFor(() => expect(sheet.getByRole("heading", { level: 3, name: title })).toHaveFocus());
};
const lastStep = "Comissão, garantia e reajuste (opcional)";
const openGroup = (sheet: Sheet, name: RegExp) => userEvent.click(sheet.getByRole("button", { name }));

async function toPeople(sheet: Sheet, kind = "Residencial") {
  await choose(sheet, kind);
  day("Início", "2026-02-01");
  if (kind === "Temporada") day("Fim", "2026-04-30");
  else await choose(sheet, "Sem prazo");
  await next(sheet, "Pessoas");
}
// From the people, already chosen.
async function toManagement(sheet: Sheet) {
  await next(sheet, "Valores");
  await userEvent.type(sheet.getByLabelText("Dia do vencimento"), "5");
  await next(sheet, "Administração");
}
// Ends in the step of the management, the first one that can register.
async function fillRequired(sheet: Sheet) {
  await toPeople(sheet);
  await pickBia(sheet);
  await toManagement(sheet);
  await choose(sheet, "Não");
}

describe("without the documents any more", () => {
  const lose = (client: ReturnType<typeof open>["client"]) =>
    act(async () => {
      client.setQueryData(currentUserKey, (user: { workspace: object } | undefined) =>
        user && { ...user, workspace: { ...user.workspace, permissions: everything.filter((one) => one !== "customer:document") } },
      );
    });
  const noAccess = "Você não tem mais acesso aos documentos.";

  it("closes the sheet of a rental and says that the text is gone", async () => {
    rentals = [rental];
    const { client } = open();
    await pressMore(/^Encerrar/);
    await userEvent.type(screen.getByLabelText(/^Motivo/), "Texto digitado");
    await lose(client);
    expect(await screen.findByText(`${noAccess} O que você digitou não foi salvo.`)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(await screen.findByText("Nenhuma locação em vigor.")).toBeInTheDocument();
  });

  it("closes an untouched registration without speaking of a text", async () => {
    const { client } = open();
    await openSheet();
    await lose(client);
    expect(await screen.findByText(noAccess)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("says nothing with no sheet open", async () => {
    rentals = [rental];
    const { client } = open();
    await screen.findByRole("button", { name: /^Mais ações/ });
    await lose(client);
    expect(await screen.findByText("Nenhuma locação em vigor.")).toBeInTheDocument();
    expect(screen.queryByText(noAccess)).not.toBeInTheDocument();
  });
});

describe("a file on its way when its place leaves the screen", () => {
  const notSure = "Confira se o arquivo da locação foi enviado.";

  async function sendAndHold() {
    let fail = () => {};
    const waiting = new Promise<void>((resolve) => (fail = resolve));
    server.use(
      http.post(`${path}/locacao/files`, async () => {
        await waiting;
        return HttpResponse.json({ error: { code: "error", field: null, message: "Erro" } }, { status: 500 });
      }),
    );
    rentals = [rental];
    const { client } = open();
    await userEvent.selectOptions(await screen.findByLabelText("Tipo do documento"), "Contrato");
    await userEvent.upload(
      screen.getByLabelText("Arquivo", { selector: "input" }),
      new NodeFile(["%PDF"], "contrato.pdf", { type: "application/pdf" }) as unknown as File,
    );
    await screen.findByRole("button", { name: "Cancelar envio" });
    return { client, fail };
  }

  it("says that it may have been sent without waiting for the network to come back", async () => {
    rentals = [rental];
    const { client } = open();
    server.use(http.post(`${path}/locacao/files`, () => HttpResponse.error()));
    await screen.findByLabelText("Tipo do documento");
    loseNetworkIn(client, `${path}/locacao/files`);
    await userEvent.selectOptions(await screen.findByLabelText("Tipo do documento"), "Contrato");
    await userEvent.upload(
      screen.getByLabelText("Arquivo", { selector: "input" }),
      new NodeFile(["%PDF"], "contrato.pdf", { type: "application/pdf" }) as unknown as File,
    );
    expect(await screen.findByText(/^Não deu para confirmar se o arquivo foi enviado\./)).toBeInTheDocument();
    expect(onlineManager.isOnline()).toBe(false);
    expect(screen.queryByRole("button", { name: "Cancelar envio" })).not.toBeInTheDocument();
  });

  it("goes on with the files closed, says that it may have failed, and still says it when they open", async () => {
    const { fail } = await sendAndHold();
    await press(/^Arquivos/);
    expect(screen.queryByRole("button", { name: "Cancelar envio" })).not.toBeInTheDocument();
    await press(/^Arquivos/);
    expect(screen.getByRole("button", { name: "Cancelar envio" })).toBeInTheDocument();
    await press(/^Arquivos/);
    fail();
    expect(await screen.findByText(notSure)).toBeInTheDocument();
    await press(/^Arquivos.*Confira se o arquivo foi enviado · Falta o contrato assinado/);
    const files = within(screen.getByRole("group", { name: "Arquivos da locação" }));
    expect(files.getByText("Não deu para confirmar se o arquivo foi enviado. Confira a lista antes de repetir.")).toBeInTheDocument();
  });

  it("says that it was not sent when the rental is not there any more", async () => {
    server.use(
      http.post(`${path}/locacao/files`, () => {
        rentals = [];
        return HttpResponse.json({ error: { code: "not_found", field: null, message: "Erro" } }, { status: 404 });
      }),
    );
    rentals = [rental];
    open();
    await userEvent.selectOptions(await screen.findByLabelText("Tipo do documento"), "Contrato");
    await userEvent.upload(
      screen.getByLabelText("Arquivo", { selector: "input" }),
      new NodeFile(["%PDF"], "contrato.pdf", { type: "application/pdf" }) as unknown as File,
    );
    expect(await screen.findByText("Nenhuma locação registrada.")).toBeInTheDocument();
    expect(await screen.findByText("Um arquivo da locação não foi enviado.")).toBeInTheDocument();
  });

  it("says it also when the rental ended meanwhile", async () => {
    const { client, fail } = await sendAndHold();
    rentals = [{ ...rental, state: "ended" }];
    await act(() => client.invalidateQueries({ queryKey: ["customers", "property-rentals"] }));
    await screen.findByRole("button", { name: "Locações anteriores (1)" });
    fail();
    expect(await screen.findByText(notSure)).toBeInTheDocument();
    // It stays until the person closes it.
    await press("Fechar");
    await waitFor(() => expect(screen.queryByText(notSure)).not.toBeInTheDocument());
  });
});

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
      { kind: "corrected", fields: ["due_day", "end"], changed_at: "2026-12-19T15:00:00Z", changed_by: { name: "Ana Exemplo" } },
    ];
    open(["customer:read", "customer:document", "property:read"]);
    expect(await screen.findByText("Bia Inventada (cliente removido)")).toBeInTheDocument();
    expect(screen.getByText("Uma pessoa teve os dados apagados.")).toBeInTheDocument();
    // How many, and never who.
    const contract = screen.getByRole("button", { name: /^Dados do contrato/, expanded: false });
    expect(contract).toHaveTextContent(/^Dados do contrato da locação de 01\/01\/2026 1 locador · /);
    expect(contract).not.toHaveTextContent("Caio");
    expect(screen.queryByRole("link", { name: "Caio Exemplo" })).not.toBeInTheDocument();
    await userEvent.click(contract);
    expect(screen.getByRole("link", { name: "Caio Exemplo" })).toHaveAttribute("href", "/clientes/caio");
    expect(screen.getByText("10% do aluguel (R$ 250,00 por mês)")).toBeInTheDocument();
    expect(screen.getByText(/^R\$ 2\.250,00 por mês/)).toBeInTheDocument();
    expect(screen.getByText("Passa pela minha conta")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar locação" })).not.toBeInTheDocument();
    // Only one button: none in front of it.
    expect(screen.queryByRole("button", { name: /^Mais ações/ })).not.toBeInTheDocument();
    await press(/^Histórico/);
    expect(
      await screen.findByText("Aluguel reajustado: de R$ 2.500,00 para R$ 2.620,50 · 4,82% · a partir de 01/01/2027"),
    ).toBeInTheDocument();
    expect(screen.getByText("Corrigido: dia do vencimento, fim")).toBeInTheDocument();
  });

  it("keeps on sight what an ended rental may still ask for", async () => {
    rentals = [
      {
        ...rental,
        state: "ended",
        guarantee: "deposit",
        guarantee_ends_on: "2020-05-31",
        ending: { ended_on: "2026-06-30", reason: "Mudou de cidade", agreed_penalty_cents: 750_000, penalty_cents: 450_000 } as Rental["ending"],
      },
    ];
    open();
    await press("Locações anteriores (1)");
    const shown = screen.getAllByRole("term").map(({ textContent }) => textContent);
    expect(shown).toEqual(
      expect.arrayContaining(["Inquilinos", "Aluguel", "Encerrada em", "Multa proporcional calculada", "Garantia até"]),
    );
    expect(shown).not.toContain("Motivo");
    expect(screen.getByText("R$ 4.500,00")).toBeVisible();
  });

  it("asks for an owner first when it is also for sale: the header offers a deal", async () => {
    owners = [];
    open(everything, undefined, "sale_and_rent");
    expect(await screen.findByText("Nenhuma locação registrada.")).toBeInTheDocument();
    expect(await screen.findByText("Para registrar uma locação, adicione antes um proprietário ao imóvel.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar locação" })).not.toBeInTheDocument();
  });

  it("leaves it to the header when it is only for rent", async () => {
    owners = [];
    renderSignedIn(
      <>
        <RegisterRental property={property} otherwise={<RentalStep property={property} />} />
        <RentalSection id="locacao" title="Locação" property={property} />
      </>,
      everything,
      "individual",
      true,
    );
    expect(await screen.findByText("Nenhuma locação registrada.")).toBeInTheDocument();
    expect(await screen.findAllByText(/adicione antes um proprietário/)).toHaveLength(1);
    expect(screen.getAllByRole("button", { name: "Ir para Proprietários" })).toHaveLength(1);
  });

  it("offers to register with the first owner, and stops with the last one", async () => {
    owners = [];
    server.use(
      http.put<never, { contact_ids: string[] }>("*/api/properties/imovel/owners", async ({ request }) => {
        owners = (await request.json()).contact_ids.map((contact_id) => ({ ...caio, contact_id, name: "Bia Inventada" }));
        return HttpResponse.json({ data: { property_version: 7, owners } });
      }),
    );
    renderSignedIn(
      <>
        <OwnersSection id="proprietarios" title="Proprietários" property={property} />
        <RentalSection id="locacao" title="Locação" property={{ ...property, purpose: "sale_and_rent" }} />
      </>,
      everything,
      "individual",
      true,
    );
    expect(await screen.findByText(/adicione antes um proprietário/)).toBeInTheDocument();
    await press("Adicionar proprietário");
    await userEvent.type(await screen.findByLabelText("Buscar cliente"), "Bia");
    await press(/^Bia Inventada/);
    await press("Salvar");
    expect(await screen.findByRole("button", { name: "Registrar locação" })).toBeInTheDocument();
    await press(/^Tirar deste imóvel/);
    await press("Tirar");
    await waitFor(() => expect(screen.queryByRole("button", { name: "Registrar locação" })).not.toBeInTheDocument());
    expect(await screen.findByText(/adicione antes um proprietário/)).toBeInTheDocument();
  });

  it("registers with only what is required, the charges of the property by month, and lands on the title", async () => {
    open();
    const sheet = await openSheet();
    expect(sheet.getByLabelText("Comissão da locação (opcional)")).toHaveAccessibleDescription(
      "Não vai sozinha para o Financeiro. Quando receber, lance lá só se ela não veio pelo extrato nem está em Comissões.",
    );
    const refused = async (...texts: string[]) => {
      await goOn(sheet);
      for (const text of texts) expect(await sheet.findByText(text)).toBeVisible();
      expect(sheet.queryByRole("button", { name: "Registrar locação" })).not.toBeInTheDocument();
    };
    await refused("Escolha o tipo de locação.", "Informe o início.", "Escolha se tem prazo.");
    await toPeople(sheet);
    expect(sheet.getByRole("checkbox", { name: "Caio Exemplo" })).toBeChecked();
    await refused("Inclua pelo menos um inquilino.");
    await pickBia(sheet);
    await next(sheet, "Valores");
    expect(sheet.getByRole("button", { name: /^Condomínio e IPTU/ })).toHaveAccessibleDescription(
      "Condomínio: R$ 480,00 por mês · IPTU: R$ 100,00 por mês",
    );
    await refused("Informe o dia do vencimento.");
    await userEvent.type(sheet.getByLabelText("Dia do vencimento"), "5");
    await next(sheet, "Administração");
    await save(sheet);
    expect(await sheet.findByText("Escolha se você administra este aluguel.")).toBeVisible();
    expect(sheet.getByRole("button", { name: "Registrar locação" })).toHaveAccessibleDescription(
      "Ainda dá para pôr a comissão da locação, a garantia e o reajuste: toque em Continuar, ou ponha depois, em Corrigir.",
    );
    expect(sent).toEqual([]);
    await choose(sheet, "Não");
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
    await next(sheet, lastStep);
    await openGroup(sheet, /^Reajuste/);
    await userEvent.type(sheet.getByLabelText("Índice"), "IPCA");
    for (let step = 0; step < 4; step += 1) await userEvent.click(sheet.getByRole("button", { name: "Voltar" }));
    await choose(sheet, "Temporada");
    expect(sheet.queryByRole("radio", { name: "Sem prazo" })).not.toBeInTheDocument();
    await goOn(sheet);
    expect(await sheet.findByText("Informe o fim.")).toBeInTheDocument();
    day("Fim", "2026-04-30");
    for (const title of ["Pessoas", "Valores", "Administração", "Comissão e garantia (opcional)"]) await next(sheet, title);
    expect(sheet.queryByRole("button", { name: /^Reajuste/ })).not.toBeInTheDocument();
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
    expect(sheet.getByLabelText("Próximo reajuste")).not.toBeVisible();
    await save(sheet);
    expect(await sheet.findByText("Recusado pela API.")).toBeVisible();
    expect(sheet.getByLabelText("Próximo reajuste")).toHaveFocus();
    expect(sheet.getByText("Etapa 5 de 5")).toBeInTheDocument();
  });

  it("asks whether the person manages the rent, in sight and with nothing chosen", async () => {
    open();
    const sheet = await openSheet();
    await toPeople(sheet);
    await pickBia(sheet);
    await toManagement(sheet);
    const question = within(sheet.getByRole("radiogroup", { name: "Você administra este aluguel?" }));
    for (const option of question.getAllByRole("radio")) expect(option).not.toBeChecked();
    await choose(sheet, "Sim");
    await save(sheet);
    await waitFor(() => expect(sheet.getByRole("radio", { name: "Passa pela minha conta" })).toHaveFocus());
    expect(sent).toEqual([]);
  });

  it.each([
    ["with the monthly control", true, "Residencial", "Com Sim, dá para controlar os pagamentos mês a mês."],
    ["of a vacation, which has no months", true, "Temporada", "Com Sim, dá para guardar também quem recebe o aluguel e a sua taxa."],
    ["without the monthly control", false, "Residencial", "Com Sim, dá para guardar também quem recebe o aluguel e a sua taxa."],
  ])("says what managing the rent is for: %s", async (_, hasMonths, kind, text) => {
    open(everything, undefined, property.purpose, hasMonths);
    const sheet = await openSheet();
    await toPeople(sheet, kind);
    await pickBia(sheet);
    await toManagement(sheet);
    expect(sheet.getByRole("radiogroup", { name: "Você administra este aluguel?" })).toHaveAccessibleDescription(
      `${text} Você pode mudar a resposta depois, em Corrigir.`,
    );
  });

  it("prefers the chosen option of a refused choice", async () => {
    answerToRegister = () =>
      HttpResponse.json(
        { error: { code: "validation_error", field: "rent_receiver", message: "Recusado pela API." } },
        { status: 422 },
      );
    open();
    const sheet = await openSheet();
    await fillRequired(sheet);
    await choose(sheet, "Sim");
    await choose(sheet, "O inquilino paga direto ao proprietário");
    await save(sheet);
    await waitFor(() =>
      expect(sheet.getByRole("radio", { name: "O inquilino paga direto ao proprietário" })).toHaveFocus(),
    );
  });

  it("shows in its field what the API says of a fee above the rent", async () => {
    answerToRegister = () =>
      HttpResponse.json(
        { error: { code: "validation_error", field: "fee", message: "A taxa não pode passar do aluguel." } },
        { status: 422 },
      );
    open();
    const sheet = await openSheet();
    await fillRequired(sheet);
    await choose(sheet, "Sim");
    await choose(sheet, "Passa pela minha conta");
    await choose(sheet, "Em reais");
    await userEvent.type(sheet.getByLabelText("Taxa por mês em reais"), "9000,00");
    await save(sheet);
    expect(await sheet.findByText("A taxa não pode passar do aluguel.")).toBeInTheDocument();
    expect(sheet.getByLabelText("Taxa por mês em reais")).toHaveFocus();
  });

  it("stays in the step of the people while no landlord is chosen", async () => {
    owners = [caio, { ...caio, contact_id: "davi", name: "Davi Modelo" }];
    open();
    const sheet = await openSheet();
    await toPeople(sheet);
    await pickBia(sheet);
    await goOn(sheet);
    expect(await sheet.findByText("Escolha o locador.")).toBeVisible();
    await waitFor(() => expect(sheet.getByRole("group", { name: "Locador" })).toHaveFocus());
    expect(sheet.getByText("Etapa 2 de 5")).toBeInTheDocument();
  });

  it("opens the step and the closed group of what was refused, from another step", async () => {
    open();
    const sheet = await openSheet();
    await fillRequired(sheet);
    await next(sheet, lastStep);
    await openGroup(sheet, /^Reajuste/);
    await userEvent.type(sheet.getByLabelText("Índice"), "x".repeat(61));
    await openGroup(sheet, /^Reajuste/);
    await userEvent.click(sheet.getByRole("button", { name: "Voltar" }));
    await save(sheet);
    expect(await sheet.findByText("Use no máximo 60 caracteres.")).toBeVisible();
    expect(sheet.getByLabelText("Índice")).toHaveFocus();
    expect(sent).toEqual([]);
  });

  it("does not take the landlord as the tenant", async () => {
    owners = [caio, { ...caio, contact_id: "bia", name: "Bia Inventada" }];
    open();
    const sheet = await openSheet();
    await toPeople(sheet);
    await pickBia(sheet);
    await userEvent.click(sheet.getByRole("checkbox", { name: "Bia Inventada" }));
    await goOn(sheet);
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
    await toPeople(sheet);
    await userEvent.click(sheet.getByRole("button", { name: "Cadastrar novo cliente" }));
    await waitFor(() => expect(sheet.getByLabelText("Nome")).toHaveFocus());
    await userEvent.type(sheet.getByLabelText("Nome"), "Davi Modelo");
    await goOn(sheet);
    expect(await sheet.findByText("Termine de cadastrar esta pessoa ou volte para a busca.")).toBeInTheDocument();
    await userEvent.type(sheet.getByLabelText("WhatsApp"), "62999990002{Enter}");
    expect(await sheet.findByRole("button", { name: "Tirar: Davi Modelo" })).toBeInTheDocument();
    expect(people).toEqual([{ name: "Davi Modelo", whatsapp: "+5562999990002", source: null }]);
    expect(sent).toEqual([]);
  });

  it.each([
    ["asks who brought the tenant and the guarantor of a property of the agency", "agency" as const, true],
    ["registers them as brought by the captor in a property of their own", "captor" as const, false],
  ])("%s", async (_, belongs_to, isAsked) => {
    const people: unknown[] = [];
    server.use(
      http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [] })),
      http.post("*/api/contacts", async ({ request }) => {
        people.push(await request.json());
        return HttpResponse.json({ data: { id: `nova-${people.length}` } }, { status: 201 });
      }),
    );
    open(everything, { belongs_to, is_captor: true, sees_everything: true, can_edit: true, can_change_captor: false });
    const sheet = await openSheet();
    await toPeople(sheet);
    const register = async (list: string, name: string, whatsapp: string) => {
      const group = within(sheet.getByRole("group", { name: list }));
      await userEvent.click(group.getByRole("button", { name: "Cadastrar novo cliente" }));
      await userEvent.type(group.getByLabelText("Nome"), name);
      await userEvent.type(group.getByLabelText("WhatsApp"), whatsapp);
      if (isAsked) {
        await userEvent.click(group.getByRole("button", { name: "Cadastrar e incluir" }));
        expect(await group.findByText("Diga quem trouxe este cliente.")).toBeInTheDocument();
        await userEvent.click(group.getByRole("radio", { name: "A imobiliária entregou" }));
        // Kept with the name through the search.
        await userEvent.click(group.getByRole("button", { name: "Buscar cliente cadastrado" }));
        await userEvent.click(group.getByRole("button", { name: "Cadastrar novo cliente" }));
        expect(group.getByRole("radio", { name: "A imobiliária entregou" })).toBeChecked();
      } else {
        expect(group.getByText("Este cliente entra como trazido por você.")).toBeInTheDocument();
        expect(group.queryByRole("radio")).not.toBeInTheDocument();
      }
      await userEvent.click(group.getByRole("button", { name: "Cadastrar e incluir" }));
      expect(await group.findByRole("button", { name: `Tirar: ${name}` })).toBeInTheDocument();
    };
    await register("Inquilinos", "Davi Modelo", "62999990002");
    await toManagement(sheet);
    await choose(sheet, "Não");
    await next(sheet, lastStep);
    await openGroup(sheet, /^Garantia/);
    await userEvent.selectOptions(sheet.getByLabelText("Tipo de garantia"), "guarantor");
    await register("Fiadores", "Lia Modelo", "62999990003");
    const ownership = isAsked ? "agency" : "me";
    expect(people).toEqual([
      { name: "Davi Modelo", whatsapp: "+5562999990002", ownership, source: null },
      { name: "Lia Modelo", whatsapp: "+5562999990003", ownership, source: null },
    ]);
  });

  it("says which button to press again when the answer about a new tenant is lost", async () => {
    server.use(
      http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [] })),
      http.post("*/api/contacts", () => HttpResponse.error()),
    );
    open();
    const sheet = await openSheet();
    await toPeople(sheet);
    const group = within(sheet.getByRole("group", { name: "Inquilinos" }));
    await userEvent.click(group.getByRole("button", { name: "Cadastrar novo cliente" }));
    await userEvent.type(group.getByLabelText("Nome"), "Davi Modelo");
    await userEvent.type(group.getByLabelText("WhatsApp"), "62999990002");
    await userEvent.click(group.getByRole("button", { name: "Cadastrar e incluir" }));
    expect(await group.findByRole("alert")).toHaveTextContent(
      /Verifique sua conexão e toque de novo em Cadastrar e incluir: se ele já estiver em Clientes, você verá o cadastro antes\.$/,
    );
  });

  it("lets who is not the captor of a broker's own property choose a tenant, but not register one", async () => {
    open(everything, {
      belongs_to: "captor", is_captor: false, captor: { name: "Caio Exemplo" }, sees_everything: true, can_edit: true, can_change_captor: false,
    });
    const sheet = await openSheet();
    await toPeople(sheet);
    const tenants = within(sheet.getByRole("group", { name: "Inquilinos" }));
    expect(tenants.getByLabelText("Buscar cliente")).toBeInTheDocument();
    expect(tenants.getByText(/trazidos por Caio Exemplo\. Para cadastrar alguém novo, peça a essa pessoa\./)).toBeInTheDocument();
    expect(tenants.queryByRole("button", { name: "Cadastrar novo cliente" })).not.toBeInTheDocument();
  });

  it("keeps the person half registered through the search and through closing the group", async () => {
    open();
    const sheet = await openSheet();
    await fillRequired(sheet);
    await next(sheet, lastStep);
    const group = sheet.getByRole("button", { name: /^Garantia/ });
    await userEvent.click(group);
    await userEvent.selectOptions(sheet.getByLabelText("Tipo de garantia"), "guarantor");
    await userEvent.click(sheet.getByRole("button", { name: "Cadastrar novo cliente" }));
    await userEvent.type(sheet.getByLabelText("Nome"), "Davi Modelo");
    await userEvent.type(sheet.getByLabelText("WhatsApp"), "62999990002");
    const whatsapp = sheet.getByLabelText<HTMLInputElement>("WhatsApp").value;
    await userEvent.click(sheet.getByRole("button", { name: "Buscar cliente cadastrado" }));
    // A search that brings a name takes the place of the name only.
    await userEvent.type(sheet.getByLabelText("Buscar cliente"), "Davi Teste");
    await userEvent.click(sheet.getByRole("button", { name: "Cadastrar novo cliente" }));
    expect(sheet.getByLabelText("Nome")).toHaveValue("Davi Teste");
    expect(sheet.getByLabelText("WhatsApp")).toHaveValue(whatsapp);
    await userEvent.click(group);
    expect(sheet.getByLabelText("Nome")).not.toBeVisible();
    await userEvent.click(group);
    expect(sheet.getByLabelText("Nome")).toHaveValue("Davi Teste");
    expect(sheet.getByLabelText("WhatsApp")).toHaveValue(whatsapp);
    expect(group).toHaveFocus();
  });

  it("does not bring back who left while another person was being registered", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(
      http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [] })),
      http.post("*/api/contacts", async () => {
        await held;
        return HttpResponse.json({ data: { id: "davi", name: "Davi Modelo" } }, { status: 201 });
      }),
    );
    open();
    const sheet = await openSheet();
    await toPeople(sheet);
    await pickBia(sheet);
    await userEvent.click(sheet.getByRole("button", { name: "Adicionar inquilino" }));
    await userEvent.click(sheet.getByRole("button", { name: "Cadastrar novo cliente" }));
    await userEvent.type(sheet.getByLabelText("Nome"), "Davi Modelo");
    await userEvent.type(sheet.getByLabelText("WhatsApp"), "62999990002{Enter}");
    expect(await sheet.findByRole("button", { name: "Cadastrando…" })).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("button", { name: "Tirar: Bia Inventada" }));
    release();
    expect(await sheet.findByRole("button", { name: "Tirar: Davi Modelo" })).toBeInTheDocument();
    expect(sheet.queryByRole("button", { name: "Tirar: Bia Inventada" })).not.toBeInTheDocument();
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

describe("the adjustment of a rental", () => {
  async function openAdjustment() {
    rentals = [rental];
    open();
    await press(/^Reajustar/);
    return within(await screen.findByRole("dialog", { name: "Reajustar aluguel" }));
  }
  const saveIt = (sheet: Sheet) => userEvent.click(sheet.getByRole("button", { name: "Salvar reajuste" }));

  it("shows before and after, proposes the next date, and sends the rent it started from", async () => {
    const sheet = await openAdjustment();
    await saveIt(sheet);
    expect(await sheet.findByText("Escolha como foi combinado.")).toBeInTheDocument();
    await choose(sheet, "Porcentagem");
    await userEvent.type(sheet.getByLabelText("Reajuste (%)"), "4,82");
    expect(sheet.getByText("De R$ 2.500,00 para R$ 2.620,50 por mês.")).toBeInTheDocument();
    day("Vale a partir de", "2027-01-01");
    expect(sheet.getByLabelText("Próximo reajuste (opcional)")).toHaveValue("2028-01-01");
    expect(sheet.queryByRole("checkbox")).not.toBeInTheDocument();
    await saveIt(sheet);
    expect(await screen.findByText("Aluguel reajustado para R$ 2.620,50.")).toBeInTheDocument();
    expect(written).toEqual([
      {
        method: "POST",
        path: "locacao/adjustments",
        body: {
          version: 3,
          percentage: "4.82",
          agreed_rent_cents: null,
          starts_on: "2027-01-01",
          next_adjustment_on: "2028-01-01",
          from_rent_cents: 250_000,
          confirms_lower_rent: false,
          confirms_early_adjustment: false,
        },
      },
    ]);
  });

  it("keeps the next date that the person chose", async () => {
    const sheet = await openAdjustment();
    day("Vale a partir de", "2027-01-01");
    day("Próximo reajuste (opcional)", "2027-07-01");
    day("Vale a partir de", "2027-02-01");
    expect(sheet.getByLabelText("Próximo reajuste (opcional)")).toHaveValue("2027-07-01");
  });

  it("asks for both ticks, and again when the number changes", async () => {
    const sheet = await openAdjustment();
    await choose(sheet, "Porcentagem");
    await userEvent.type(sheet.getByLabelText("Reajuste (%)"), "-1");
    day("Vale a partir de", "2026-12-31");
    await saveIt(sheet);
    expect(await sheet.findByText("Confirme a redução.")).toBeInTheDocument();
    expect(sheet.getByText("Confirme o reajuste antes de um ano.")).toBeInTheDocument();
    for (const tick of sheet.getAllByRole("checkbox")) await userEvent.click(tick);
    await userEvent.type(sheet.getByLabelText("Reajuste (%)"), ",5");
    for (const tick of sheet.getAllByRole("checkbox")) expect(tick).not.toBeChecked();
    await saveIt(sheet);
    expect(written).toEqual([]);
    for (const tick of sheet.getAllByRole("checkbox")) await userEvent.click(tick);
    await saveIt(sheet);
    await waitFor(() => expect(written).toHaveLength(1));
    expect(written[0]?.body).toMatchObject({
      percentage: "-1.5",
      confirms_lower_rent: true,
      confirms_early_adjustment: true,
    });
  });

  it("takes the refused tick away when the number does not ask for it any more", async () => {
    const sheet = await openAdjustment();
    await choose(sheet, "Porcentagem");
    await userEvent.type(sheet.getByLabelText("Reajuste (%)"), "-1");
    day("Vale a partir de", "2027-01-01");
    await saveIt(sheet);
    expect(await sheet.findByText("Confirme a redução.")).toBeInTheDocument();
    await userEvent.clear(sheet.getByLabelText("Reajuste (%)"));
    await userEvent.type(sheet.getByLabelText("Reajuste (%)"), "4,82");
    await waitFor(() => expect(sheet.queryByText("O aluguel vai diminuir.")).not.toBeInTheDocument());
    expect(sheet.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  // What the page of the property reads then may close the sheet, and only one that is not sending says what was lost.
  it("reads the property again after a refusal only when the form knows of it", async () => {
    rentals = [rental];
    answerToWrite = () =>
      HttpResponse.json({ error: { code: "forbidden", field: null, message: "Sem permissão." } }, { status: 403 });
    const { client } = open();
    const wasSending: boolean[] = [];
    client.setQueryData(["properties", "record", "imovel", "overview"], {});
    client.getQueryCache().subscribe((event) => {
      if (event.type !== "updated" || event.action.type !== "invalidate" || event.query.queryKey[0] !== "properties") return;
      wasSending.push(document.querySelector("[data-slot=form-sheet-footer][data-pending]") !== null);
    });
    await press(/^Reajustar/);
    const sheet = within(await screen.findByRole("dialog"));
    await choose(sheet, "Porcentagem");
    await userEvent.type(sheet.getByLabelText("Reajuste (%)"), "4,82");
    day("Vale a partir de", "2027-01-01");
    await saveIt(sheet);
    await waitFor(() => expect(wasSending).not.toHaveLength(0));
    expect(wasSending).not.toContain(true);
  });

  it("brings the tick that only the API asked for, with the focus", async () => {
    answerToWrite = () =>
      HttpResponse.json(
        { error: { code: "validation_error", field: "confirms_early_adjustment", message: "Confirme antes." } },
        { status: 422 },
      );
    const sheet = await openAdjustment();
    await choose(sheet, "Porcentagem");
    await userEvent.type(sheet.getByLabelText("Reajuste (%)"), "4,82");
    day("Vale a partir de", "2027-01-01");
    await saveIt(sheet);
    expect(await sheet.findByText("Confirme antes.")).toBeInTheDocument();
    await waitFor(() =>
      expect(sheet.getByRole("checkbox", { name: "Confirmo o reajuste antes de um ano" })).toHaveFocus(),
    );
  });

  it("goes to the row when the adjustment was already undone in another tab", async () => {
    const last = { id: "ultimo", old_rent_cents: 250_000, new_rent_cents: 262_050, percentage: "4.82", starts_on: "2027-01-01" };
    rentals = [{ ...rental, last_adjustment: last, can_undo_adjustment: true }];
    changes = [{ kind: "adjusted", fields: [], changed_by: null, adjustment: last, changed_at: "2026-12-20T15:00:00Z" }];
    answerToWrite = () => {
      rentals = [rental];
      return HttpResponse.json({ error: { code: "conflict", field: null, message: "Mudou." } }, { status: 409 });
    };
    open();
    await pressMore(/^Histórico/);
    await press("Desfazer reajuste");
    await press("Desfazer");
    await waitFor(() => expect(screen.queryByRole("button", { name: "Desfazer reajuste" })).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByText(/^Aluguel reajustado: /).closest("li")).toHaveFocus());
  });

  it.each([
    ["0", "Com 0%, o aluguel não muda."],
    ["-100", "A redução precisa ser menor que 100%."],
    ["100,01", "O reajuste vai até 100%."],
    ["4,82001", "Use até 4 casas decimais, como 4,82."],
  ])("refuses %s%% as the API does", async (typed, message) => {
    const sheet = await openAdjustment();
    await choose(sheet, "Porcentagem");
    await userEvent.type(sheet.getByLabelText("Reajuste (%)"), typed);
    await saveIt(sheet);
    expect(await sheet.findByText(message)).toBeInTheDocument();
    expect(written).toEqual([]);
  });

  it("starts again from the new rent when it changed elsewhere", async () => {
    answerToWrite = () =>
      HttpResponse.json({ error: { code: "conflict", field: null, message: "Mudou." } }, { status: 409 });
    const sheet = await openAdjustment();
    await choose(sheet, "Novo valor");
    await userEvent.type(sheet.getByLabelText("Novo aluguel por mês"), "2.700,00");
    day("Vale a partir de", "2027-01-01");
    rentals = [{ ...rental, version: 4, rent_cents: 260_000 }];
    await saveIt(sheet);
    await userEvent.click(await sheet.findByRole("button", { name: "Recarregar" }));
    expect(await sheet.findByText("Aluguel antes do reajuste: R$ 2.600,00 por mês.")).toBeInTheDocument();
  });

  // A click in Safari leaves the focus on what is around the button.
  it("goes to the row also when the focus was left around the button", async () => {
    const last = { id: "ultimo", old_rent_cents: 250_000, new_rent_cents: 262_050, percentage: "4.82", starts_on: "2027-01-01" };
    rentals = [{ ...rental, last_adjustment: last, can_undo_adjustment: true }];
    changes = [{ kind: "adjusted", fields: [], changed_by: null, adjustment: last, changed_at: "2026-12-20T15:00:00Z" }];
    const { promise: held, resolve: release } = Promise.withResolvers<void>();
    server.use(
      http.delete("*/api/properties/imovel/rentals/locacao/adjustments/ultimo", async () => {
        await held;
        rentals = [rental];
        return HttpResponse.json({ data: rental });
      }),
    );
    open();
    await pressMore(/^Histórico/);
    await press("Desfazer reajuste");
    await press("Desfazer");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    screen.getByRole("main").focus();
    release();
    await waitFor(() => expect(screen.getByText(/^Aluguel reajustado: /).closest("li")).toHaveFocus());
  });

  it("undoes only the last one, and leaves the focus on its row", async () => {
    const last = { id: "ultimo", old_rent_cents: 250_000, new_rent_cents: 262_050, percentage: "4.82", starts_on: "2027-01-01" };
    const row = { kind: "adjusted" as const, fields: [], changed_by: null };
    rentals = [{ ...rental, last_adjustment: last, can_undo_adjustment: true }];
    changes = [
      { ...row, adjustment: last, changed_at: "2026-12-20T15:00:00Z" },
      { ...row, adjustment: { ...last, id: "anterior" }, changed_at: "2025-12-20T15:00:00Z" },
    ];
    answerToWrite = () => {
      rentals = [rental];
      return HttpResponse.json({ data: rental });
    };
    open();
    await pressMore(/^Histórico/);
    await press("Desfazer reajuste");
    const dialog = within(await screen.findByRole("alertdialog", { name: "Desfazer este reajuste?" }));
    expect(dialog.getByText("O aluguel volta para R$ 2.500,00. O histórico guarda os dois.")).toBeInTheDocument();
    await userEvent.click(dialog.getByRole("button", { name: "Desfazer" }));
    expect(await screen.findByText("Reajuste desfeito. O aluguel voltou para R$ 2.500,00.")).toBeInTheDocument();
    expect(written).toEqual([{ method: "DELETE", path: "locacao/adjustments/ultimo?version=3", body: null }]);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Desfazer reajuste" })).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getAllByText(/^Aluguel reajustado: /)[0]?.closest("li")).toHaveFocus());
  });
});

describe("the correction of a rental", () => {
  async function openCorrection() {
    open();
    if (rentals[0]?.state === "ended") await press("Locações anteriores (1)");
    await pressMore(/^Corrigir/);
    return within(await screen.findByRole("dialog", { name: "Corrigir locação" }));
  }
  const saveIt = (sheet: Sheet) => userEvent.click(sheet.getByRole("button", { name: "Salvar correção" }));

  it("comes filled, keeps a landlord who is no longer an owner, and says that the day of transfer leaves", async () => {
    rentals = [{ ...rental, landlords: [{ contact_id: "davi", name: "Davi Modelo", is_removed: false }] }];
    const sheet = await openCorrection();
    const has = (name: RegExp, text: string) => expect(sheet.getByRole("button", { name })).toHaveAccessibleDescription(text);
    has(/^Contrato/, "Residencial · início em 01/01/2026 · sem prazo");
    has(/^Pessoas/, "Locador: Davi Modelo · Inquilinos: Bia Inventada");
    has(/^Valores/, "R$ 2.500,00 por mês · vence no dia 5");
    has(/^Administração/, "Você administra · Passa pela minha conta · taxa de 10% · repasse no dia 10");
    has(/^Garantia/, "Não informado");
    for (const name of [/^Pessoas/, /^Valores/, /^Administração/]) await openGroup(sheet, name);
    expect(sheet.getByRole("checkbox", { name: "Davi Modelo" })).toBeChecked();
    expect(sheet.getByRole("checkbox", { name: "Caio Exemplo" })).not.toBeChecked();
    expect(sheet.getByLabelText("Dia do repasse (opcional)")).toHaveValue("10");
    await choose(sheet, "O inquilino paga direto ao proprietário");
    expect(sheet.getByText("Ao salvar, o dia do repasse sai.")).toBeInTheDocument();
    await userEvent.clear(sheet.getByLabelText("Dia do vencimento"));
    await userEvent.type(sheet.getByLabelText("Dia do vencimento"), "7");
    await openGroup(sheet, /^Valores/);
    has(/^Valores/, "R$ 2.500,00 por mês · vence no dia 7");
    await saveIt(sheet);
    expect(await screen.findByText("Locação corrigida.")).toBeInTheDocument();
    expect(written).toEqual([
      {
        method: "PUT",
        path: "locacao",
        body: {
          version: 3,
          ended_on: null,
          confirms_new_ended_on: false,
          condominium_fee_payer: null,
          property_tax_payer: null,
          amounts_from: null,
          terms: {
            kind: "residential",
            landlord_ids: ["davi"],
            tenant_ids: ["bia"],
            guarantor_ids: [],
            starts_on: "2026-01-01",
            ends_on: null,
            has_no_end: true,
            rent_cents: 250_000,
            condominium_fee_cents: null,
            property_tax_cents: null,
            due_day: 7,
            guarantee: null,
            guarantee_ends_on: null,
            adjustment_index: null,
            next_adjustment_on: null,
            management: { rent_receiver: "landlord", fee_cents: null, fee_percentage: "10", fee_base: "rent", transfer_day: null },
            brokerage_cents: null,
          },
        },
      },
    ]);
  });

  describe("with the percentage of each landlord", () => {
    const group = "Porcentagem de cada locador (opcional)";
    const shareOf = (sheet: Sheet, name: string) => sheet.getByLabelText(`Porcentagem de ${name}`);
    async function openShares(isOn = true) {
      rentals = [
        {
          ...rental,
          landlords: [
            { contact_id: "caio", name: "Caio Exemplo", is_removed: false, share: "60" },
            { contact_id: "davi", name: "Davi Modelo", is_removed: false, share: "40" },
          ],
        },
      ];
      const { client } = open();
      if (isOn) {
        act(() => void client.setQueryData<object>(currentUserKey, (user) => user && { ...user, transfer_shares_enabled: true }));
      }
      expect(await screen.findByText(/· 60%$/)).toBeInTheDocument();
      await pressMore(/^Corrigir/);
      const sheet = within(await screen.findByRole("dialog", { name: "Corrigir locação" }));
      await openGroup(sheet, /^Administração/);
      return sheet;
    }

    it("sends all of them in the order of the landlords, and none when all are blank", async () => {
      const sheet = await openShares();
      expect(shareOf(sheet, "Caio Exemplo")).toHaveValue("60");
      await userEvent.clear(shareOf(sheet, "Caio Exemplo"));
      await saveIt(sheet);
      expect(await sheet.findByText("Informe a porcentagem de todos, ou deixe todas em branco.")).toBeInTheDocument();
      expect(written).toEqual([]);
      await userEvent.type(shareOf(sheet, "Caio Exemplo"), "60,5");
      await saveIt(sheet);
      await waitFor(() => expect(written).toHaveLength(1));
      expect(written[0]?.body).toMatchObject({ terms: { landlord_ids: ["caio", "davi"], landlord_shares: ["60.5", "40"] } });
    });

    it("sends an empty list when all are blank", async () => {
      const sheet = await openShares();
      await userEvent.clear(shareOf(sheet, "Caio Exemplo"));
      await userEvent.clear(shareOf(sheet, "Davi Modelo"));
      await saveIt(sheet);
      await waitFor(() => expect(written).toHaveLength(1));
      expect(written[0]?.body).toMatchObject({ terms: { landlord_shares: [] } });
    });

    it("shows in the group what the API says of the sum", async () => {
      const message = "As porcentagens precisam somar 100%. Agora somam 90%.";
      answerToWrite = () =>
        HttpResponse.json({ error: { code: "validation_error", field: "landlord_shares", message } }, { status: 422 });
      const sheet = await openShares();
      await userEvent.clear(shareOf(sheet, "Caio Exemplo"));
      await userEvent.type(shareOf(sheet, "Caio Exemplo"), "50");
      await saveIt(sheet);
      expect(await sheet.findByText(message)).toBeVisible();
      expect(sheet.getByRole("group", { name: group })).toHaveFocus();
    });

    it("asks for none, and sends none, when the tenant pays the landlord", async () => {
      const sheet = await openShares();
      await choose(sheet, "O inquilino paga direto ao proprietário");
      expect(sheet.queryByRole("group", { name: group })).not.toBeInTheDocument();
      await saveIt(sheet);
      await waitFor(() => expect(written).toHaveLength(1));
      expect(written[0]?.body).not.toHaveProperty("terms.landlord_shares");
    });

    it("has no field for them while they are turned off", async () => {
      const sheet = await openShares(false);
      expect(sheet.queryByRole("group", { name: group })).not.toBeInTheDocument();
    });
  });

  it("reminds of the files when a person leaves", async () => {
    rentals = [rental];
    const sheet = await openCorrection();
    expect(sheet.queryByText(/^Sai desta locação/)).not.toBeInTheDocument();
    await openGroup(sheet, /^Pessoas/);
    await userEvent.click(sheet.getByRole("button", { name: /^Tirar/ }));
    expect(
      await sheet.findByText(
        "Sai desta locação: Bia Inventada. O contrato assinado e a vistoria não mudam sozinhos: troque os arquivos.",
      ),
    ).toBeInTheDocument();
  });

  it("does not offer to take out who the captor does not see, and sends them back by the reference", async () => {
    const eva = { contact_id: null, reference: "ref-eva", name: "Eva Modelo", whatsapp: "+5562999990002", is_removed: false };
    rentals = [{ ...rental, tenants: [...rental.tenants, eva] }];
    const sheet = await openCorrection();
    await openGroup(sheet, /^Pessoas/);
    expect(sheet.getByText("Eva Modelo")).toBeInTheDocument();
    expect(sheet.getAllByRole("button", { name: /^Tirar/ }).map((button) => button.textContent)).toEqual(["Tirar: Bia Inventada"]);
    expect(sheet.getAllByText("Só o titular ou um administrador pode tirar quem não é seu cliente.")).toHaveLength(1);
    await userEvent.click(sheet.getByRole("button", { name: /^Tirar/ }));
    await saveIt(sheet);
    await waitFor(() => expect(written).toHaveLength(1));
    expect(written[0]?.body).toMatchObject({ terms: { tenant_ids: ["ref-eva"] } });
  });

  it("takes the refused tick away when the end goes back to the saved day", async () => {
    rentals = [
      { ...rental, state: "ended", can_adjust: false, ending: { ended_on: "2026-11-30", reason: null, agreed_penalty_cents: null, penalty_cents: null } },
    ];
    const sheet = await openCorrection();
    await openGroup(sheet, /^Encerramento/);
    day("Data do encerramento", "2026-10-31");
    await saveIt(sheet);
    expect(await sheet.findByText("Confirme a nova data.")).toBeInTheDocument();
    day("Data do encerramento", "2026-11-30");
    await waitFor(() => expect(sheet.queryByRole("checkbox", { name: "Confirmo a nova data" })).not.toBeInTheDocument());
  });

  it("says both rents when the adjustment only starts later, and to undo it only when that can be done", async () => {
    const last_adjustment = { id: "a", old_rent_cents: 250_000, new_rent_cents: 262_050, percentage: "4.82", starts_on: "2099-01-01" };
    rentals = [{ ...rental, last_adjustment, can_undo_adjustment: true }];
    const sheet = await openCorrection();
    await openGroup(sheet, /^Valores/);
    expect(sheet.getByText(/^Aluguel: /)).toHaveTextContent(
      "Aluguel: R$ 2.500,00 por mês e R$ 2.620,50 por mês a partir de 01/01/2099. Ele já foi reajustado. Para consertar o valor, desfaça o último reajuste em Mais ações, Histórico.",
    );
  });

  it("does not change the rent after an adjustment", async () => {
    rentals = [
      {
        ...rental,
        last_adjustment: { id: "a", old_rent_cents: 240_000, new_rent_cents: 250_000, percentage: null, starts_on: "2026-06-01" },
      },
    ];
    const sheet = await openCorrection();
    await openGroup(sheet, /^Valores/);
    expect(sheet.queryByLabelText("Aluguel por mês")).not.toBeInTheDocument();
    expect(sheet.getByText(/^Aluguel: /)).toHaveTextContent(/Ele já foi reajustado e não muda por aqui\.$/);
  });

  it("asks for a tick to move the end of one that ended", async () => {
    rentals = [
      { ...rental, state: "ended", can_adjust: false, ending: { ended_on: "2026-11-30", reason: null, agreed_penalty_cents: null, penalty_cents: null } },
    ];
    const sheet = await openCorrection();
    await openGroup(sheet, /^Encerramento/);
    expect(sheet.queryByRole("checkbox", { name: "Confirmo a nova data" })).not.toBeInTheDocument();
    day("Data do encerramento", "2026-10-31");
    await saveIt(sheet);
    expect(await sheet.findByText("Confirme a nova data.")).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("checkbox", { name: "Confirmo a nova data" }));
    await saveIt(sheet);
    await waitFor(() => expect(written).toHaveLength(1));
    expect(written[0]?.body).toMatchObject({ ended_on: "2026-10-31", confirms_new_ended_on: true });
  });

  it("is not offered to who cannot change", async () => {
    rentals = [rental];
    open(["customer:read", "customer:document", "property:read"]);
    expect(await screen.findByRole("button", { name: /^Histórico/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^(Reajustar|Corrigir)/ })).not.toBeInTheDocument();
  });
});

describe("a rental registered by mistake", () => {
  it("is removed for good after a confirmation, with the focus on the section", async () => {
    rentals = [rental];
    answerToWrite = () => {
      rentals = [];
      return new HttpResponse(null, { status: 204 });
    };
    open([...everything, "property:manage"]);
    await pressMore(/^Excluir registro/);
    const dialog = within(await screen.findByRole("alertdialog", { name: "Excluir o registro desta locação?" }));
    expect(dialog.getByText(/O imóvel vai para Fora do mercado.*Não dá para desfazer\.$/)).toBeInTheDocument();
    await userEvent.click(dialog.getByRole("button", { name: "Excluir registro" }));
    expect(await screen.findByText("Registro da locação excluído.")).toBeInTheDocument();
    expect(written).toEqual([{ method: "DELETE", path: "locacao?version=3", body: null }]);
    expect(await screen.findByText("Nenhuma locação registrada.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Locação" })).toHaveFocus());
  });

  it("shows the files that go too, read when the question opens, or that they could not be read", async () => {
    rentals = [rental];
    const contract = {
      id: "contrato",
      kind: "contract",
      file_name: "contrato-inventado.pdf",
      content_type: "application/pdf",
      size_bytes: 1000,
      created_at: "2026-12-20T12:00:00Z",
      sent_by: null,
    };
    let answer = (): Response => HttpResponse.json({ data: [], can_send: true, can_remove: true });
    server.use(http.get(`${path}/locacao/files`, () => answer()));
    open([...everything, "property:manage"]);
    expect(await screen.findByText("Falta o contrato assinado.")).toBeInTheDocument();
    // Sent in another tab.
    answer = () => HttpResponse.json({ data: [contract], can_send: true, can_remove: true });
    await pressMore(/^Excluir registro/);
    const dialog = within(await screen.findByRole("alertdialog"));
    expect(await dialog.findByText("Contrato: contrato-inventado.pdf")).toBeInTheDocument();
    expect(dialog.getByRole("status")).toHaveTextContent(/^Arquivos que serão apagados \(1\):$/);
    await userEvent.click(dialog.getByRole("button", { name: "Cancelar" }));
    answer = () => new HttpResponse(null, { status: 400 });
    await pressMore(/^Excluir registro/);
    const again = within(await screen.findByRole("alertdialog"));
    expect(await again.findByText(/^Não foi possível conferir os arquivos\./)).toBeInTheDocument();
    expect(again.queryByText("Contrato: contrato-inventado.pdf")).not.toBeInTheDocument();
    expect(written).toEqual([]);
  });

  it("is not offered without the permission to manage", async () => {
    rentals = [rental];
    open();
    await press(/^Mais ações/);
    expect(screen.getByRole("button", { name: /^Encerrar/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Excluir registro/ })).not.toBeInTheDocument();
  });
});

describe("the end of a rental", () => {
  const passed: Rental = {
    ...rental,
    state: "end_passed",
    ends_on: "2026-11-30",
    can_renew: true,
    can_go_on_without_end: true,
  };
  const ended: Rental = {
    ...rental,
    state: "ended",
    can_adjust: false,
    can_end: false,
    can_undo_ending: true,
    ending: { ended_on: "2026-12-20", reason: null, agreed_penalty_cents: null, penalty_cents: null },
  };
  const openPage = (status: RentalProperty["status"] = "rented", permissions = everything) =>
    renderSignedIn(
      <>
        <RentalEndAlert property={{ ...property, status }} />
        <RentalSection id="locacao" title="Locação" property={{ ...property, status }} />
        <Toaster />
      </>,
      permissions,
      "individual",
      true,
    );
  const alert = async () => within(await screen.findByRole("note"));

  it("asks at the top what happened, and leaves with the focus on the rental once it is renewed", async () => {
    rentals = [passed];
    answerToWrite = () => {
      rentals = [{ ...rental, ends_on: "2028-11-30" }];
      return HttpResponse.json({ data: rentals[0] });
    };
    openPage();
    const top = await alert();
    expect(top.getByText("O prazo da locação terminou em 30/11/2026.")).toBeInTheDocument();
    await userEvent.click(top.getByRole("button", { name: "Renovar" }));
    const sheet = within(await screen.findByRole("dialog", { name: "Renovar locação" }));
    day("Novo fim", "2026-11-30");
    await userEvent.click(sheet.getByRole("button", { name: "Renovar" }));
    expect(await sheet.findByText("O novo fim precisa ser depois de 30/11/2026.")).toBeInTheDocument();
    day("Novo fim", "2028-11-30");
    await userEvent.click(sheet.getByRole("button", { name: "Renovar" }));
    expect(await screen.findByText("Locação renovada até 30/11/2028.")).toBeInTheDocument();
    expect(written).toEqual([
      { method: "PUT", path: "locacao/end", body: { version: 3, ends_on: "2028-11-30", has_no_end: false } },
    ]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Locação" })).toHaveFocus());
    expect(screen.queryByRole("note")).not.toBeInTheDocument();
  });

  it("asks it only there: the section keeps the others behind one button", async () => {
    rentals = [passed];
    openPage("rented", [...everything, "property:manage"]);
    await alert();
    await press(/^Mais ações/);
    const section = within(screen.getByRole("region", { name: "Locação" }));
    expect(section.queryByRole("button", { name: /^(Renovar|Encerrar|Segue)/ })).not.toBeInTheDocument();
    for (const name of [/^Reajustar/, /^Corrigir/, /^Arquivos/, /^Histórico/, /^Excluir registro/]) {
      expect(section.getByRole("button", { name })).toBeInTheDocument();
    }
  });

  it.each([
    [false, /^Reajustar/, /^Renovar/],
    [true, /^Renovar/, /^Reajustar/],
  ])("has at sight only the next step, and gives the focus back to the button behind the other: renews %s", async (can_renew, next, other) => {
    rentals = [{ ...rental, ends_on: "2099-11-30", can_renew }];
    openPage("rented", [...everything, "property:manage"]);
    const more = await screen.findByRole("button", { name: /^Mais ações/ });
    expect(more).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByRole("button", { name: next })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: other })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^(Encerrar|Corrigir|Excluir registro)/ })).not.toBeInTheDocument();
    for (const [name, role] of [[/^Encerrar/, "dialog"], [/^Excluir registro/, "alertdialog"]] as const) {
      await pressMore(name);
      await screen.findByRole(role);
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.getByRole("button", { name })).toHaveFocus());
    }
  });

  it("lands on the section when another tab answered while the sheet was open", async () => {
    rentals = [passed];
    const { client } = openPage();
    await userEvent.click((await alert()).getByRole("button", { name: "Renovar" }));
    await screen.findByRole("dialog", { name: "Renovar locação" });
    rentals = [rental];
    await client.invalidateQueries({ queryKey: ["customers"] });
    await waitFor(() => expect(screen.queryByText("O prazo da locação terminou em 30/11/2026.")).not.toBeInTheDocument());
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.getByRole("heading", { name: "Locação" })).toHaveFocus());
  });

  it("goes on without an end after a confirmation", async () => {
    rentals = [passed];
    answerToWrite = () => {
      rentals = [rental];
      return HttpResponse.json({ data: rental });
    };
    openPage();
    await userEvent.click((await alert()).getByRole("button", { name: "Segue sem prazo" }));
    const dialog = within(await screen.findByRole("alertdialog", { name: "A locação segue sem prazo?" }));
    await userEvent.click(dialog.getByRole("button", { name: "Segue sem prazo" }));
    expect(await screen.findByText("A locação segue sem prazo.")).toBeInTheDocument();
    expect(written).toEqual([{ method: "PUT", path: "locacao/end", body: { version: 3, ends_on: null, has_no_end: true } }]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Locação" })).toHaveFocus());
  });

  it("has no alert for who cannot answer it", async () => {
    rentals = [passed];
    openPage("rented", ["customer:read", "customer:document", "property:read"]);
    expect(await screen.findByText("Prazo terminou")).toBeInTheDocument();
    expect(screen.queryByRole("note")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^(Renovar|Encerrar|Segue)/ })).not.toBeInTheDocument();
  });

  it("shows the penalty that the API calculates, only before the end, and ends with it", async () => {
    rentals = [{ ...rental, ends_on: "2099-11-30", term_started_on: "2026-06-01" }];
    const asked: unknown[] = [];
    server.use(
      http.post(`${path}/locacao/penalty-previews`, async ({ request }) => {
        asked.push(await request.json());
        return HttpResponse.json({
          data: { has_penalty: true, penalty_cents: 450_000, months_left: "18.5", total_months: "30" },
        });
      }),
    );
    answerToWrite = () => {
      rentals = [ended];
      return HttpResponse.json({ data: ended });
    };
    openPage("off_market");
    await pressMore(/^Encerrar/);
    const sheet = within(await screen.findByRole("dialog", { name: "Encerrar locação" }));
    for (const refused of ["2025-12-31", "2099-10-30"]) {
      day("Data do encerramento", refused);
      expect(sheet.queryByText("Multa proporcional")).not.toBeInTheDocument();
    }
    day("Data do encerramento", "2026-12-20");
    await userEvent.type(sheet.getByLabelText("Multa combinada (opcional)"), "7500,00");
    expect(await sheet.findByText("Multa pelo tempo que falta: R$ 4.500,00")).toBeInTheDocument();
    expect(sheet.getByText("R$ 7.500,00 × 18,5 meses que faltam ÷ 30 meses de contrato.")).toBeInTheDocument();
    expect(sheet.getByText("Conta feita sobre o prazo da renovação.")).toBeInTheDocument();
    expect(asked).toEqual([{ ended_on: "2026-12-20", agreed_penalty_cents: 750_000 }]);
    await userEvent.type(sheet.getByLabelText("Motivo (opcional)"), "Mudou de cidade");
    await userEvent.click(sheet.getByRole("button", { name: "Encerrar locação" }));
    await waitFor(() => expect(written).toHaveLength(1));
    expect(written[0]).toEqual({
      method: "POST",
      path: "locacao/ending",
      body: { version: 3, ended_on: "2026-12-20", reason: "Mudou de cidade", agreed_penalty_cents: 750_000 },
    });
    const box = (await screen.findByText("Locação encerrada em 20/12/2026.")).closest("div");
    await waitFor(() => expect(box).toHaveFocus());
    expect(box).toHaveTextContent("O imóvel está Fora do mercado.");
    // Not calculated again for a rental that already ended.
    expect(asked).toHaveLength(1);
  });

  it("does not take a day to come, nor one before the start", async () => {
    rentals = [rental];
    openPage();
    await pressMore(/^Encerrar/);
    const sheet = within(await screen.findByRole("dialog", { name: "Encerrar locação" }));
    const send = () => userEvent.click(sheet.getByRole("button", { name: "Encerrar locação" }));
    day("Data do encerramento", "2099-01-01");
    await send();
    expect(await sheet.findByText("A data do encerramento não pode ser depois de hoje.")).toBeInTheDocument();
    day("Data do encerramento", "2025-12-31");
    expect(await sheet.findByText("O encerramento não pode ser antes do início.")).toBeInTheDocument();
    expect(written).toEqual([]);
  });

  it("puts the property back on the market, or undoes the ending", async () => {
    rentals = [ended];
    const statuses: unknown[] = [];
    server.use(
      http.put("*/api/properties/imovel/status", async ({ request }) => {
        statuses.push(await request.json());
        return HttpResponse.json({ data: { ...property, status: "available" } });
      }),
    );
    answerToWrite = () => {
      rentals = [rental];
      return HttpResponse.json({ data: rental });
    };
    openPage("off_market");
    await press("Marcar como Disponível");
    expect(await screen.findByText("Situação alterada para Disponível.")).toBeInTheDocument();
    expect(statuses).toEqual([{ version: 1, status: "available" }]);
    await press("Desfazer encerramento");
    await press("Desfazer");
    expect(await screen.findByText("Encerramento desfeito. A locação está em vigor.")).toBeInTheDocument();
    expect(written).toEqual([{ method: "DELETE", path: "locacao/ending?version=3", body: null }]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Locação" })).toHaveFocus());
  });

  it("does not say that a sold property is off the market", async () => {
    rentals = [ended];
    openPage("sold");
    expect(await screen.findByText("Locação encerrada em 20/12/2026.")).toBeInTheDocument();
    expect(screen.queryByText(/Fora do mercado/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Marcar como Disponível" })).not.toBeInTheDocument();
  });
});

describe("the monthly control right after registering", () => {
  const control: MonthControl = {
    rental_version: 3,
    is_on: false,
    is_managed: true,
    has_removed_party: false,
    can_change: true,
    rent_receiver: "broker",
    first_month: "2027-01",
    earliest_month: "2026-01",
    latest_month: "2028-02",
    charged_month: null,
    is_charged_month_fixed: false,
    months_to_change_from: [],
    has_condominium_fee: false,
    condominium_fee: null,
    has_property_tax: false,
    property_tax: null,
    brokerage_missing_cents: null,
  };
  const title = "Controlar o mês a mês";
  const months = () => screen.findByRole("heading", { name: /^Meses/ });

  async function register(answers: string[], { fromHeader = false, hasMonths = true, now = control } = {}) {
    let current = now;
    const read = () => {
      reads.push("month-control");
      return HttpResponse.json({ data: current });
    };
    server.use(
      http.get(`${path}/locacao/month-control`, read),
      http.put(`${path}/locacao/month-control`, () => {
        current = { ...control, is_on: true, charged_month: "previous" };
        return HttpResponse.json({ data: current });
      }),
      http.get(`${path}/locacao/months`, () => HttpResponse.json(page([]))),
    );
    renderSignedIn(
      <main tabIndex={-1}>
        {fromHeader && (
          <header>
            <RegisterRental property={property} />
          </header>
        )}
        <RentalSection id="locacao" title="Locação" property={property} />
        <Toaster />
      </main>,
      everything,
      "individual",
      true,
      false,
      hasMonths,
    );
    await waitFor(() => expect(screen.getAllByRole("button", { name: "Registrar locação" })).toHaveLength(fromHeader ? 2 : 1));
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar locação" })[0]!);
    const sheet = within(await screen.findByRole("dialog", { name: "Registrar locação" }));
    await fillRequired(sheet);
    for (const name of answers) await choose(sheet, name);
    await save(sheet);
    expect(await screen.findByText("Locação registrada.")).toBeInTheDocument();
    expect(sent).toHaveLength(1);
  }
  const managed = ["Sim", "Passa pela minha conta"];

  it.each([false, true])("opens it, and saves it, with the focus on the months (from the header: %s)", async (fromHeader) => {
    await register(managed, { fromHeader });
    const sheet = within(await screen.findByRole("dialog", { name: title }));
    const why = "Com o controle, você acompanha o que recebeu, o que está atrasado e o que falta repassar.";
    expect(sheet.getByText(`A locação já está salva. ${why} Se preferir, feche e ligue depois, em Meses.`)).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: "Registrar locação" })).not.toBeInTheDocument();
    await userEvent.click(sheet.getByRole("radio", { name: /^De janeiro/ }));
    await userEvent.click(sheet.getByRole("button", { name: "Começar controle" }));
    expect(await screen.findByText("Controle mês a mês ligado.")).toBeInTheDocument();
    const heading = await months();
    await waitFor(() => expect(heading).toHaveFocus());
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("promises nothing of receiving nor of transferring when the tenant pays the landlord", async () => {
    await register(["Sim", "O inquilino paga direto ao proprietário"], { now: { ...control, rent_receiver: "landlord" } });
    const sheet = within(await screen.findByRole("dialog", { name: title }));
    const why = "Com o controle, você acompanha cada mês e o que está atrasado.";
    expect(sheet.getByText(`A locação já está salva. ${why} Se preferir, feche e ligue depois, em Meses.`)).toBeInTheDocument();
  });

  it("keeps the rental of who closes it, lands on the months, and does not ask again", async () => {
    await register(managed);
    await screen.findByRole("dialog", { name: title });
    await userEvent.keyboard("{Escape}");
    const heading = await months();
    await waitFor(() => expect(heading).toHaveFocus());
    expect(screen.getByRole("link", { name: "Bia Inventada" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: title })).toBeInTheDocument();
    screen.getByRole("heading", { name: "Locação" }).focus();
    await act(async () => {});
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it.each([
    { why: "nobody manages it", answers: [], registered: { management: null } },
    { why: "it is of a vacation", answers: managed, registered: { kind: "vacation" as const } },
    { why: "the account has no monthly control", answers: managed, hasMonths: false },
    { why: "the API does not let it be turned on", answers: managed, now: { ...control, can_change: false } },
  ])("does not open it when $why", async ({ answers, registered, hasMonths, now }) => {
    answerToRegister = () => {
      const saved = { ...rental, ...registered };
      rentals = [saved];
      return HttpResponse.json({ data: saved }, { status: 201 });
    };
    await register(answers, { hasMonths, now });
    await waitFor(() => expect(screen.getByRole("heading", { name: "Locação" })).toHaveFocus());
    if (now) await screen.findByText("O controle mês a mês não está ligado.");
    await act(async () => {});
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});

describe("the step in the header", () => {
  const header = (permissions = everything) =>
    renderSignedIn(
      <>
        <RegisterRental property={property} otherwise={<RentalStep property={property} />} />
        <h2 id="locacao" tabIndex={-1}>
          Locação
        </h2>
        <h2 id="proprietarios" tabIndex={-1}>
          Proprietários
        </h2>
      </>,
      permissions,
      "individual",
      true,
    );
  const ownerFirst = "Para registrar uma locação, adicione antes um proprietário ao imóvel.";

  it("asks for the owner that is missing, and leads there", async () => {
    owners = [];
    header();
    expect(await screen.findByText(ownerFirst)).toBeInTheDocument();
    await press("Ir para Proprietários");
    expect(screen.getByRole("heading", { name: "Proprietários" })).toHaveFocus();
    expect(screen.queryByRole("button", { name: "Ir para Locação" })).not.toBeInTheDocument();
  });

  it("only leads to the section with a rental in force, or without the permission", async () => {
    rentals = [rental];
    const { unmount } = header();
    await press("Ir para Locação");
    expect(screen.getByRole("heading", { name: "Locação" })).toHaveFocus();
    expect(screen.queryByText(ownerFirst)).not.toBeInTheDocument();
    unmount();
    owners = [];
    header(["customer:read", "property:read"]);
    expect(screen.getByRole("button", { name: "Ir para Locação" })).toBeInTheDocument();
    await act(async () => {});
    expect(screen.queryByText(ownerFirst)).not.toBeInTheDocument();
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
