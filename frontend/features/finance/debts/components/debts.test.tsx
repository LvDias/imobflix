import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { successOf } from "@/test/contract";
import { server } from "@/test/server";
import { saveUnanswered } from "../../shared/messages";
import { DebtsPage } from "./debts-page";
import { NetWorthPage } from "./net-worth-page";

type Schemas = components["schemas"];
type CardDebt = Schemas["CardDebtDto"];
type Loan = Schemas["LoanDto"];
type Asset = Schemas["AssetDto"];

vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro/dividas",
  useSearchParams: () => new URLSearchParams(),
}));

const inBook = "*/api/finance/books/empresa";

const debt = (id: string, changes: Partial<CardDebt> = {}): CardDebt => ({
  id,
  version: 3,
  name: id,
  balance: 400_000,
  monthly_rate: "12.5",
  monthly_payment: 60_000,
  card: null,
  ...changes,
});
const loan = (id: string, changes: Partial<Loan> = {}): Loan => ({
  id,
  version: 2,
  name: id,
  installment: 120_000,
  total_installments: 48,
  paid_installments: 12,
  remaining_installments: 36,
  next_due_on: "2027-01-10",
  due_day: 10,
  outstanding: 3_600_000,
  monthly_rate: "1.2",
  ...changes,
});
const asset = (id: string, changes: Partial<Asset> = {}): Asset => ({
  id,
  version: 4,
  name: id,
  kind: "vehicle",
  value: 5_000_000,
  valued_on: "2026-12-10",
  note: null,
  ...changes,
});
const payoff = { months: 11, year: 2027, month: 11, interest: 210_000 };

let debts: CardDebt[];
let plan: Schemas["PayoffPlanDto"];
let loans: Loan[];
let payments: Schemas["LoanPaymentDto"][];
let assets: Asset[];
let netWorth: Schemas["NetWorthDto"];
let catalog: Schemas["CatalogDto"];
let sent: { method: string; path: string; body: unknown }[];

const showAt = (width: number) =>
  vi
    .spyOn(window, "matchMedia")
    .mockImplementation(
      (query) =>
        Object.assign(new EventTarget(), {
          matches: width >= Number(/min-width: (\d+)px/.exec(query)?.[1] ?? Infinity),
        }) as unknown as MediaQueryList,
    );

const refuse = (status: number, code: string, message = "Recusado", field: string | null = null) =>
  HttpResponse.json({ error: { code, message, field } }, { status });

const accept =
  (data: unknown) =>
  async ({ request }: { request: Request }) => {
    const text = await request.text();
    const { pathname, search } = new URL(request.url);
    sent.push({
      method: request.method,
      path: pathname.split("/books/empresa")[1] + search,
      body: text ? JSON.parse(text) : null,
    });
    return HttpResponse.json({ data }, { status: successOf(request) });
  };

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  showAt(360);
  sent = [];
  debts = [debt("Cartão Azul"), debt("Cartão Verde", { balance: 230_000, monthly_rate: "9.9" })];
  plan = {
    debts: [
      { id: "Cartão Azul", payoff },
      { id: "Cartão Verde", payoff: { months: 1, year: 2027, month: 1, interest: 0 } },
    ],
    total: { months: 26, year: 2029, month: 2, interest: 390_000 },
  };
  loans = [loan("Carro")];
  payments = [
    { id: "p12", number: 12, entry_id: "e12", date: "2026-12-10", amount: 120_000 },
    { id: "p11", number: 11, entry_id: "e11", date: "2026-11-10", amount: 118_000 },
  ];
  assets = [asset("Sala", { kind: "property", value: 30_000_000 }), asset("Carro")];
  netWorth = { assets: 35_000_000, investments: 1_000_000, loans: 3_600_000, card_debts: 630_000, net_worth: 31_770_000 };
  catalog = {
    accounts: [],
    cards: [{ id: "azul", name: "Azul", limit: 500_000, closing_day: 5, due_day: 12, version: 1 }],
    categories: [
      { id: "vendas", name: "Vendas", group: "income", version: 1 },
      { id: "escritorio", name: "Escritório", group: "expense", version: 1 },
      { id: "amortizacao", name: "Amortização", group: "expense", version: 1 },
    ],
    subcategories: [],
    ids_with_entries: [],
  };
  return () => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  };
});

const total = (values: number[]) => values.reduce((sum, value) => sum + value, 0);

function open(page: React.ReactNode, search = "?livro=empresa") {
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({ data: { id: "ana", workspace: { id: "w", role: "owner", permissions: ["finance:access"] } } }),
    ),
    http.get("*/api/finance/books", () =>
      HttpResponse.json({ data: [{ id: "empresa", name: "Empresa Exemplo", kind: "business", version: 1, member_ids: [] }] }),
    ),
    http.get(`${inBook}/catalog`, () => HttpResponse.json({ data: catalog })),
    http.get(`${inBook}/card-debts`, () =>
      HttpResponse.json({ data: debts, plan, total: total(debts.map(({ balance }) => balance)) }),
    ),
    http.get(`${inBook}/loans`, () =>
      HttpResponse.json({ data: loans, total: total(loans.map(({ outstanding }) => outstanding)) }),
    ),
    http.get(`${inBook}/loans/:id/payments`, () => HttpResponse.json({ data: payments })),
    http.get(`${inBook}/assets`, () =>
      HttpResponse.json({ data: assets, total: total(assets.map(({ value }) => value)) }),
    ),
    http.get(`${inBook}/net-worth`, () => HttpResponse.json({ data: netWorth })),
  );
  render(
    <QueryClientProvider client={createQueryClient()}>
      <NuqsTestingAdapter searchParams={search} hasMemory>
        {page}
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
}

const openDebts = (search?: string) => open(<DebtsPage />, search);
const openNetWorth = () => open(<NetWorthPage />);
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
// The main button of a step waits for a moment, against a double press.
const pressReady = async (name: string) => {
  await waitFor(() => expect(screen.getByRole("button", { name })).toBeEnabled());
  await press(name);
};
const confirm = async (name: string) =>
  userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name }));
const type = async (label: string | RegExp, value: string) => {
  const field = await screen.findByLabelText(label);
  await userEvent.clear(field);
  if (value) await userEvent.type(field, value);
};
const region = (name: string) => screen.findByRole("region", { name });

describe("card debts", () => {
  it("shows the total and the debts in payment order, with the plan of each", async () => {
    openDebts();
    expect(await screen.findByText(/^Total em dívidas/)).toHaveTextContent("Total em dívidas: R$ 42.300,00");
    expect(screen.getByText(/^Cartões · Empréstimos/)).toHaveTextContent("Cartões R$ 6.300,00 · Empréstimos R$ 36.000,00");
    const [first, second] = within(await region("Dívidas de cartão")).getAllByRole("listitem");
    expect(first).toHaveTextContent(
      "1.Cartão AzulPague esta primeiroSaldo R$ 4.000,00Taxa 12,5% ao mêsPagamento R$ 600,00 por mêsQuita em 11 meses (novembro de 2027)Juros até o fim: R$ 2.100,00",
    );
    expect(second).toHaveTextContent("Quita em 1 mês (janeiro de 2027)");
    expect(second).not.toHaveTextContent("Pague esta primeiro");
    expect(
      screen.getByText("No ritmo atual, você quita tudo em 26 meses e paga R$ 3.900,00 de juros."),
    ).toBeInTheDocument();
  });

  it("says which debt never ends, also in the table", async () => {
    showAt(1280);
    plan = { debts: [{ id: "Cartão Azul", payoff: null }, { id: "Cartão Verde", payoff }], total: null };
    openDebts();
    const table = await screen.findByRole("table", { name: "Dívidas de cartão, na ordem de pagamento" });
    const [, first, second] = within(table).getAllByRole("row");
    expect(first).toHaveTextContent("Não quita com o pagamento atual.");
    expect(second).toHaveTextContent("11 mesesnovembro de 2027R$ 2.100,00");
    expect(screen.getByText("Uma das dívidas não quita com o pagamento atual.")).toBeInTheDocument();
  });

  it("simulates an extra payment, and says when it cannot", async () => {
    const asked: (string | null)[] = [];
    let fails = true;
    openDebts();
    server.use(
      http.get(`${inBook}/payoff-simulation`, ({ request }) => {
        asked.push(new URL(request.url).searchParams.get("extra"));
        if (fails) return refuse(429, "rate_limited");
        const saved = { ...plan, total: { months: 14, year: 2028, month: 2, interest: 207_000 } };
        return HttpResponse.json({
          data: { without_extra: plan, with_extra: saved, saving: { months: 12, interest: 183_000 } },
        });
      }),
    );
    await press(/^E se você pagar mais por mês/);
    await type(/^Pagamento extra/, "300");
    await press("Simular");
    expect(await screen.findByText("Não foi possível concluir. Verifique sua conexão e tente de novo.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cartão Azul" })).toBeInTheDocument();
    fails = false;
    await press("Simular");
    expect(
      await screen.findByText(
        "Pagando R$ 300,00 a mais por mês, você quita em 14 meses em vez de 26 e economiza R$ 1.830,00 em juros.",
      ),
    ).toBeInTheDocument();
    expect(asked).toEqual(["30000", "30000"]);
    await type(/^Pagamento extra/, "");
    await press("Simular");
    expect(await screen.findByText(/^No ritmo atual/)).toBeInTheDocument();
  });

  it("shows the list first, and keeps the result in sight when the line is closed", async () => {
    server.use(
      http.get(`${inBook}/payoff-simulation`, () =>
        HttpResponse.json({ data: { without_extra: plan, with_extra: plan, saving: { months: 0, interest: 0 } } }),
      ),
    );
    openDebts("?livro=empresa&extra=30000");
    const debtButton = await screen.findByRole("button", { name: "Cartão Azul" });
    const result = await screen.findByText("A lista acima mostra o ritmo atual, sem o extra.");
    expect(debtButton.compareDocumentPosition(result)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    expect(screen.getByLabelText(/^Pagamento extra/)).toBeVisible();
    expect(screen.getByLabelText(/^Pagamento extra/)).toHaveValue("300,00");
    await press("E se você pagar mais por mês?");
    expect(screen.getByLabelText(/^Pagamento extra/)).not.toBeVisible();
    expect(result).toBeVisible();
    expect(screen.getByRole("button", { name: /Com R\$\s300,00 a mais por mês$/ })).toBeInTheDocument();
  });

  it("ignores an extra in the address that is not an amount", async () => {
    openDebts("?livro=empresa&extra=-500");
    expect(await screen.findByText(/^No ritmo atual/)).toBeInTheDocument();
    expect(screen.getByLabelText(/^Pagamento extra/)).toHaveValue("");
    expect(screen.getByLabelText(/^Pagamento extra/)).not.toBeVisible();
  });

  it("registers a debt", async () => {
    server.use(http.post(`${inBook}/card-debts`, accept(debt("Novo"))));
    openDebts();
    await press("Nova dívida");
    await press("Salvar");
    expect(await screen.findAllByText("Preencha este campo.")).toHaveLength(4);
    await type("Nome da dívida", "Novo");
    await userEvent.selectOptions(screen.getByLabelText("Cartão (opcional)"), "Azul");
    await type("Saldo devedor em reais", "1.500");
    await type("Taxa de juros ao mês (%)", "0");
    await type("Pagamento por mês em reais", "200,5");
    await press("Salvar");
    expect(await screen.findByText("Dívida salva.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        method: "POST",
        path: "/card-debts",
        body: {
          action_id: expect.any(String),
          name: "Novo",
          card: "azul",
          balance: 150_000,
          monthly_rate: "0",
          monthly_payment: 20_050,
        },
      },
    ]);
  });

  it("keeps a removed card when the balance is updated", async () => {
    debts = [debt("Cartão Azul", { card: { id: "velho", name: "Velho" } })];
    server.use(http.put(`${inBook}/card-debts/:id`, accept(debts[0])));
    openDebts();
    await press("Cartão Azul");
    expect(await screen.findByLabelText("Cartão (opcional)")).toHaveDisplayValue("Velho (excluído dos ajustes)");
    await type("Saldo devedor em reais", "3.900");
    await press("Salvar");
    expect(await screen.findByText("Dívida salva.")).toBeInTheDocument();
    expect(sent[0].body).toEqual({
      version: 3,
      name: "Cartão Azul",
      card: "velho",
      balance: 390_000,
      monthly_rate: "12.5",
      monthly_payment: 60_000,
    });
  });

  it("removes a debt after asking", async () => {
    server.use(http.delete(`${inBook}/card-debts/:id`, accept(debts[1])));
    openDebts();
    await press("Cartão Verde");
    await press("Excluir dívida");
    expect(await screen.findByText("Ela sai do total e do patrimônio. Os lançamentos não mudam.")).toBeInTheDocument();
    await confirm("Excluir dívida");
    expect(await screen.findByText("Dívida excluída.")).toBeInTheDocument();
    expect(sent.map(({ path }) => decodeURI(path))).toEqual(["/card-debts/Cartão Verde?version=3"]);
  });

  it("has no simulator without debts and each section fails alone", async () => {
    debts = [];
    loans = [];
    openDebts();
    expect(await screen.findByText("Nenhuma dívida de cartão.")).toBeInTheDocument();
    expect(await screen.findByText("Nenhum empréstimo.")).toBeInTheDocument();
    expect(await screen.findByText(/^Total em dívidas/)).toHaveTextContent("R$ 0,00");
    expect(screen.queryByRole("button", { name: /^E se você pagar mais/ })).not.toBeInTheDocument();
  });

  it("does not show a total when one part is missing", async () => {
    openDebts();
    server.use(http.get(`${inBook}/loans`, () => refuse(403, "forbidden")));
    expect(await screen.findByText("Não foi possível carregar os empréstimos.")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Cartão Azul" })).toBeInTheDocument();
    expect(screen.queryByText(/^Total em dívidas/)).not.toBeInTheDocument();
  });
});

describe("loans", () => {
  it("shows the open ones and keeps the paid off closed", async () => {
    loans = [
      loan("Carro"),
      loan("Reforma", { monthly_rate: null }),
      loan("Moto", { paid_installments: 48, remaining_installments: 0, outstanding: 0 }),
    ];
    openDebts();
    const section = await region("Empréstimos e financiamentos");
    expect(await within(section).findByRole("button", { name: "Carro" })).toBeInTheDocument();
    const [car] = within(section).getAllByRole("listitem");
    expect(car).toHaveTextContent(
      "CarroSaldo devedor R$ 36.000,00Próxima: 10/01/2027 · R$ 1.200,00Registrar parcela paga",
    );
    expect(screen.getByText("48 de 48 parcelas pagas", { exact: false })).not.toBeVisible();
    await userEvent.click(screen.getByText("Quitados (1)"));
    expect(screen.getByText("48 de 48 parcelas pagas", { exact: false })).toBeVisible();
  });

  it("registers a loan and maps a refused field", async () => {
    let answer: Parameters<typeof http.post>[1] = () =>
      refuse(422, "validation", "Informe de 1 a 600 parcelas.", "total_installments");
    server.use(http.post(`${inBook}/loans`, (info) => answer(info)));
    openDebts();
    await press("Novo empréstimo");
    await type("Nome", "Moto");
    await press("Continuar");
    expect(await screen.findByText("Preencha este campo.")).toBeVisible();
    expect(screen.getByLabelText("Total de parcelas")).not.toBeVisible();
    await type("Valor da parcela em reais", "500");
    await press("Continuar");
    await waitFor(() => expect(screen.getByRole("heading", { level: 3, name: "Parcelas e vencimento" })).toHaveFocus());
    await type("Total de parcelas", "10");
    await type("Parcelas já pagas", "11");
    await userEvent.type(screen.getByLabelText("Vencimento da próxima parcela"), "2027-01-31");
    await pressReady("Salvar");
    expect(await screen.findByText("Não pode passar do total de parcelas.")).toBeInTheDocument();
    await type("Parcelas já pagas", "0");
    await press("Salvar");
    expect(await screen.findByText("Informe de 1 a 600 parcelas.")).toBeInTheDocument();
    answer = accept(loan("Moto"));
    await press("Salvar");
    expect(await screen.findByText("Empréstimo salvo.")).toBeInTheDocument();
    expect(sent[0].body).toEqual({
      action_id: expect.any(String),
      name: "Moto",
      installment: 50_000,
      total_installments: 10,
      paid_installments: 0,
      next_due_on: "2027-01-31",
      monthly_rate: null,
    });
  });

  it("asks the day of every month only when the date leaves a doubt", async () => {
    server.use(http.post(`${inBook}/loans`, accept(loan("Moto"))));
    openDebts();
    await press("Novo empréstimo");
    await type("Nome", "Moto");
    await type("Valor da parcela em reais", "500");
    await press("Continuar");
    await type("Total de parcelas", "10");
    const date = screen.getByLabelText("Vencimento da próxima parcela");
    await userEvent.type(date, "2027-02-27");
    expect(screen.queryByLabelText("Dia do vencimento")).not.toBeInTheDocument();
    await userEvent.clear(date);
    await userEvent.type(date, "2027-02-28");
    const day = await screen.findByLabelText("Dia do vencimento");
    expect(within(day).getAllByRole("option").map(({ textContent }) => textContent)).toEqual([
      "Escolha", "Dia 28", "Dia 29", "Dia 30", "Dia 31",
    ]);
    expect(day).toHaveValue("");
    await pressReady("Salvar");
    await waitFor(() => expect(day).toHaveFocus());
    expect(day).toHaveAccessibleDescription("Escolha o dia do vencimento. É o dia nos outros meses. Nos mais curtos, vale o último dia.");
    expect(sent).toEqual([]);
    await userEvent.selectOptions(day, "Dia 31");
    await press("Salvar");
    expect(await screen.findByText("Empréstimo salvo.")).toBeInTheDocument();
    expect(sent[0].body).toMatchObject({ next_due_on: "2027-02-28", due_day: 31 });
  });

  it("shows the saved day, and asks again when it does not fit the new date", async () => {
    loans = [loan("Carro", { next_due_on: "2027-02-28", due_day: 29 })];
    server.use(http.put(`${inBook}/loans/:id`, accept(loan("Carro"))));
    openDebts();
    await press("Carro");
    expect(await screen.findByLabelText("Dia do vencimento")).toHaveValue("29");
    const date = screen.getByLabelText("Vencimento da próxima parcela");
    await userEvent.clear(date);
    await userEvent.type(date, "2027-04-30");
    expect(await screen.findByLabelText("Dia do vencimento")).toHaveValue("");
    await userEvent.selectOptions(screen.getByLabelText("Dia do vencimento"), "Dia 30");
    await press("Salvar");
    expect(await screen.findByText("Empréstimo salvo.")).toBeInTheDocument();
    expect(sent[0].body).toMatchObject({ next_due_on: "2027-04-30", due_day: 30, version: 2 });
  });

  it("records an installment as an expense of Amortização", async () => {
    server.use(http.post(`${inBook}/loans/:id/payments`, accept(loan("Carro", { remaining_installments: 35 }))));
    openDebts();
    await press("Registrar parcela paga de Carro");
    expect(await screen.findByText("Parcela 13 de 48")).toBeInTheDocument();
    expect(screen.getByRole("dialog")).toHaveTextContent(
      "Se esta parcela já entrou pela importação do extrato, não registre de novo: edite o empréstimo, mude “Parcelas já pagas” para 13 e atualize “Vencimento da próxima parcela”.",
    );
    expect(screen.getByLabelText("Data do pagamento")).toHaveAccessibleDescription("O dia em que o dinheiro saiu da conta.");
    expect(screen.getByLabelText("Categoria")).toHaveDisplayValue("Amortização");
    expect(screen.queryByRole("option", { name: "Vendas" })).not.toBeInTheDocument();
    await press("Registrar parcela 13");
    expect(await screen.findByText("Parcela registrada. Faltam 35.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        method: "POST",
        path: "/loans/Carro/payments",
        body: { number: 13, amount: 120_000, date: "2026-12-22", category: "amortizacao" },
      },
    ]);
  });

  it("does not ask for a next due date when the installment is the last one", async () => {
    loans = [loan("Carro", { paid_installments: 47, remaining_installments: 1 })];
    openDebts();
    await press("Registrar parcela paga de Carro");
    expect(await screen.findByText(/mude “Parcelas já pagas” para 48\.$/)).toBeInTheDocument();
  });

  it("says that the last installment pays the loan off", async () => {
    server.use(http.post(`${inBook}/loans/:id/payments`, accept(loan("Carro", { remaining_installments: 0 }))));
    openDebts();
    await press("Registrar parcela paga de Carro");
    await press("Registrar parcela 13");
    expect(await screen.findByText("Parcela registrada. Empréstimo quitado.")).toBeInTheDocument();
  });

  it("moves to the next installment when someone has just recorded this one", async () => {
    server.use(
      http.post(`${inBook}/loans/:id/payments`, () => {
        loans = [loan("Carro", { version: 3, paid_installments: 13, remaining_installments: 35, next_due_on: "2027-02-10" })];
        return refuse(409, "refused", "Esta parcela já foi registrada.");
      }),
    );
    openDebts();
    await press("Registrar parcela paga de Carro");
    await press("Registrar parcela 13");
    expect(await screen.findByText("Esta parcela já foi registrada.")).toBeInTheDocument();
    expect(
      await screen.findByText("A parcela 13 já foi registrada. A próxima é a 14 de 48."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Registrar parcela 14" })).toBeInTheDocument();
  });

  it("says why the sheet closed when someone has just recorded the last installment", async () => {
    loans = [loan("Carro", { paid_installments: 47, remaining_installments: 1 })];
    server.use(
      http.post(`${inBook}/loans/:id/payments`, () => {
        loans = [loan("Carro", { version: 3, paid_installments: 48, remaining_installments: 0, outstanding: 0 })];
        return refuse(409, "refused", "Esta parcela já foi registrada.");
      }),
    );
    openDebts();
    await press("Registrar parcela paga de Carro");
    await press("Registrar parcela 48");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Esta parcela já foi registrada.")).toBeInTheDocument();
    expect(await screen.findByText("Quitados (1)")).toBeInTheDocument();
  });

  it("does not move to another installment on its own while the sheet is open", async () => {
    let failed = false;
    server.use(
      http.post(`${inBook}/loans/:id/payments`, () => {
        failed = true;
        loans = [loan("Carro", { version: 3, paid_installments: 13, remaining_installments: 35, next_due_on: "2027-02-10" })];
        return refuse(429, "rate_limited");
      }),
    );
    openDebts();
    await press("Registrar parcela paga de Carro");
    await press("Registrar parcela 13");
    await waitFor(() => expect(failed).toBe(true));
    await waitFor(() => expect(screen.getByText(/^Próxima: 10\/02\/2027/)).toBeInTheDocument());
    expect(screen.getByText("Parcela 13 de 48")).toBeInTheDocument();
  });

  it("keeps the installment after a lost answer that was saved, while the list shows the next one", async () => {
    const numbers: unknown[] = [];
    server.use(
      http.post(`${inBook}/loans/:id/payments`, async ({ request }) => {
        numbers.push(((await request.json()) as { number: number }).number);
        loans = [loan("Carro", { version: 3, paid_installments: 13, remaining_installments: 35, next_due_on: "2027-02-10" })];
        return HttpResponse.error();
      }),
    );
    openDebts();
    await press("Registrar parcela paga de Carro");
    await press("Registrar parcela 13");
    expect(await screen.findByText(saveUnanswered)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText(/^Próxima: 10\/02\/2027/)).toBeInTheDocument());
    expect(screen.getByText("Parcela 13 de 48")).toBeInTheDocument();
    await press("Registrar parcela 13");
    await waitFor(() => expect(numbers).toEqual([13, 13]));
  });

  it("says why the sheet closed when the lost answer was of the last installment", async () => {
    loans = [loan("Carro", { paid_installments: 47, remaining_installments: 1 })];
    server.use(
      http.post(`${inBook}/loans/:id/payments`, () => {
        loans = [loan("Carro", { version: 3, paid_installments: 48, remaining_installments: 0, outstanding: 0 })];
        return HttpResponse.error();
      }),
    );
    openDebts();
    await press("Registrar parcela paga de Carro");
    await press("Registrar parcela 48");
    expect(
      await screen.findByText("O envio de “Registrar parcela paga” pode ter sido salvo. Confira antes de repetir."),
    ).toBeInTheDocument();
    expect(await screen.findByText("Quitados (1)")).toBeInTheDocument();
  });

  it("points to Ajustes when the book has no category of expense", async () => {
    catalog.categories = [];
    openDebts();
    await press("Registrar parcela paga de Carro");
    expect(await screen.findByRole("link", { name: "Ir para categorias" })).toHaveAttribute(
      "href",
      "/financeiro/ajustes?livro=empresa&secao=categorias",
    );
  });

  it("leads from an installment to its entry, whatever the loan is called now", async () => {
    loans = [loan("Carro", { name: "Financiamento do carro" })];
    openDebts();
    await press("Financiamento do carro");
    expect(await screen.findByRole("link", { name: /da parcela 12$/ })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos?livro=empresa&ano=2026&mes=12&lancamento=e12",
    );
  });

  it("undoes the last installment and only it", async () => {
    server.use(http.delete(`${inBook}/loans/:id/payments/:payment`, accept(loan("Carro"))));
    openDebts();
    await press("Carro");
    expect(await screen.findByRole("link", { name: /da parcela 11$/ })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos?livro=empresa&ano=2026&mes=11&lancamento=e11",
    );
    await press("Desfazer última parcela");
    expect(
      await screen.findByText("O gasto de R$ 1.200,00 será excluído e a parcela 12 volta a ficar em aberto."),
    ).toBeInTheDocument();
    await confirm("Desfazer parcela");
    expect(await screen.findByText("Parcela desfeita.")).toBeInTheDocument();
    expect(sent.map(({ path }) => path)).toEqual(["/loans/Carro/payments/p12"]);
  });

  it("shows why an installment cannot be undone", async () => {
    const reason = "O número de parcelas pagas foi alterado depois deste registro.";
    server.use(http.delete(`${inBook}/loans/:id/payments/:payment`, () => refuse(409, "refused", reason)));
    openDebts();
    await press("Carro");
    await press("Desfazer última parcela");
    await confirm("Desfazer parcela");
    expect(await screen.findByText(reason)).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Carro" })).toBeInTheDocument();
  });

  it("hides the undoing while there are changes to save", async () => {
    openDebts();
    await press("Carro");
    await screen.findByRole("button", { name: "Desfazer última parcela" });
    await type("Nome", "Carro novo");
    expect(screen.queryByRole("button", { name: "Desfazer última parcela" })).not.toBeInTheDocument();
    expect(screen.getByText("Salve ou cancele as mudanças para desfazer uma parcela registrada.")).toBeInTheDocument();
  });

  const onScreen = "O que você digitou continua na tela.";
  const failed = `“Desfazer parcela” falhou. ${onScreen}`;
  const unsure = "Não deu para confirmar se “Desfazer parcela” foi feito. Verifique sua conexão e confira em Dívidas antes de repetir.";

  it.each([
    { answer: "a success", respond: accept(loan("Carro")), said: "Parcela desfeita.", isOutdated: true },
    { answer: "a refusal", respond: () => refuse(409, "refused", "Recusado agora."), said: "Recusado agora.", why: failed, isOutdated: false },
    { answer: "none", respond: () => HttpResponse.error(), said: unsure, why: onScreen, isOutdated: false },
    { answer: "a stale one", respond: () => refuse(409, "conflict"), said: "Estes dados foram alterados em outro lugar.", why: failed, isOutdated: true },
    { answer: "a loan that is gone", respond: () => refuse(404, "not_found"), said: "Não encontramos este registro. Ele pode já ter sido removido ou ter saído da sua lista.", why: failed, isOutdated: true },
  ])("keeps what was typed while the undoing was on its way: $answer", async ({ respond, said, why, isOutdated }) => {
    const { promise: held, resolve: release } = Promise.withResolvers<void>();
    server.use(
      http.delete(`${inBook}/loans/:id/payments/:payment`, async (info) => {
        await held;
        return respond(info);
      }),
    );
    openDebts();
    await press("Carro");
    await press("Desfazer última parcela");
    await confirm("Desfazer parcela");
    await type("Nome", "Carro novo");
    release();
    expect(await screen.findByText(said)).toBeInTheDocument();
    if (why) expect(screen.getByText(why)).toBeInTheDocument();
    if (isOutdated) {
      const outdated = /^O empréstimo mudou, e o que você digitou não pode mais ser salvo aqui\./;
      expect(await screen.findByText(outdated)).toBeVisible();
      const save = screen.getByRole("button", { name: "Salvar" });
      expect(save).toHaveAttribute("aria-disabled", "true");
      expect(save).toHaveAccessibleDescription(outdated);
    } else {
      expect(screen.getByText("Salve ou cancele as mudanças para desfazer uma parcela registrada.")).toBeVisible();
      expect(screen.getByRole("button", { name: "Salvar" })).not.toHaveAttribute("aria-disabled", "true");
    }
    expect(screen.queryByRole("button", { name: "Desfazer última parcela" })).not.toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Carro" })).toBeInTheDocument();
    expect(screen.getByLabelText("Nome")).toHaveValue("Carro novo");
  });

  it("shows why a loan with installments cannot be removed", async () => {
    const reason = "Este empréstimo tem parcelas registradas. Desfaça os registros antes de excluir.";
    server.use(http.delete(`${inBook}/loans/:id`, () => refuse(409, "refused", reason)));
    openDebts();
    await press("Carro");
    await press("Excluir empréstimo");
    expect(await screen.findByText(/é preciso desfazer cada uma antes, e os gastos delas também são excluídos/)).toBeInTheDocument();
    await confirm("Excluir empréstimo");
    expect(await screen.findByText(reason)).toBeInTheDocument();
  });
});

describe("net worth", () => {
  it("shows the four parts with their sign and where each comes from", async () => {
    openNetWorth();
    const statement = await region("Composição");
    expect(await within(statement).findByText("Patrimônio líquido")).toBeInTheDocument();
    expect(within(statement).getAllByRole("definition").map(({ textContent }) => textContent)).toEqual([
      "+mais R$ 350.000,00",
      "+mais R$ 10.000,00",
      "−menos R$ 6.300,00",
      "−menos R$ 36.000,00",
      "R$ 317.700,00",
    ]);
    expect(within(statement).getAllByRole("link").map((link) => link.getAttribute("href"))).toEqual([
      "#bens",
      "/financeiro/lancamentos?livro=empresa&ano=2026&mes=todos&grupo=investimento%2Cresgate&situacao=efetivado",
      "/financeiro/dividas?livro=empresa",
      "/financeiro/dividas?livro=empresa",
    ]);
    expect(within(statement).getByText("Não entram o saldo das contas bancárias nem as faturas de cartão em aberto.")).toBeVisible();
    const explained = within(statement).getByText(/Rendimentos não entram\.$/);
    expect(explained).not.toBeVisible();
    await press(/^Como os investimentos são contados/);
    expect(explained).toBeVisible();
    expect(within(statement).queryByText(/^Suas dívidas são maiores/)).not.toBeInTheDocument();
  });

  it.each([
    ["2027-01-01T02:59:00Z", "2026"],
    ["2027-01-01T03:00:00Z", "2026"],
    ["2027-01-05T15:00:00Z", "2026"],
    ["2027-02-01T03:00:00Z", "2027"],
  ])("says which year of the investments it opens, at %s", async (now, year) => {
    vi.setSystemTime(new Date(now));
    openNetWorth();
    const link = await screen.findByRole("link", { name: /^Ver os de \d{4}\s?, Investimentos acumulados$/ });
    expect(link).toHaveTextContent(`Ver os de ${year}`);
    expect(link.getAttribute("href")).toContain(`&ano=${year}&mes=todos&`);
  });

  it("explains a negative net worth", async () => {
    netWorth = { ...netWorth, assets: 0, net_worth: -3_230_000 };
    openNetWorth();
    expect(
      await screen.findByText("Suas dívidas são maiores que seus bens e investimentos."),
    ).toBeInTheDocument();
    expect(within(await region("Composição")).getAllByRole("definition").at(-1)).toHaveTextContent("menos R$ 32.300,00");
  });

  it("lists the assets, as a table from 768 px on", async () => {
    showAt(768);
    openNetWorth();
    const table = await screen.findByRole("table", { name: "Bens, do maior valor para o menor" });
    expect(within(table).getAllByRole("row").map(({ textContent }) => textContent)).toEqual([
      "BemTipoAvaliado emValor",
      "SalaImóvel10/12/2026R$ 300.000,00",
      "CarroVeículo10/12/2026R$ 50.000,00",
    ]);
  });

  it("registers the first asset", async () => {
    assets = [];
    server.use(http.post(`${inBook}/assets`, accept(asset("Notebook"))));
    openNetWorth();
    expect(await screen.findByText("Nenhum bem cadastrado")).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Novo bem" })[1]);
    await type("Nome do bem", "Notebook");
    await userEvent.selectOptions(screen.getByLabelText("Tipo"), "Equipamento");
    await type("Valor estimado em reais", "4.500");
    await press("Salvar");
    expect(await screen.findByText("Bem salvo.")).toBeInTheDocument();
    expect(sent[0].body).toEqual({
      action_id: expect.any(String),
      name: "Notebook",
      kind: "equipment",
      value: 450_000,
      valued_on: "2026-12-22",
      note: null,
    });
  });

  it("changes and removes an asset with its version", async () => {
    server.use(
      http.put(`${inBook}/assets/:id`, accept(assets[1])),
      http.delete(`${inBook}/assets/:id`, accept(assets[1])),
    );
    openNetWorth();
    await press("Carro");
    await type("Observação (opcional)", "Revisado");
    await press("Salvar");
    expect(await screen.findByText("Bem salvo.")).toBeInTheDocument();
    await press("Carro");
    await press("Excluir bem");
    await confirm("Excluir bem");
    expect(await screen.findByText("Bem excluído.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        method: "PUT",
        path: "/assets/Carro",
        body: { version: 4, name: "Carro", kind: "vehicle", value: 5_000_000, valued_on: "2026-12-10", note: "Revisado" },
      },
      { method: "DELETE", path: "/assets/Carro?version=4", body: null },
    ]);
  });

  it("fails by part", async () => {
    openNetWorth();
    server.use(http.get(`${inBook}/net-worth`, () => refuse(403, "forbidden")));
    expect(await screen.findByText("Não foi possível carregar o patrimônio.")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Sala" })).toBeInTheDocument();
  });
});

describe("what every form keeps", () => {
  const forms = [
    {
      path: "card-debts",
      page: <DebtsPage />,
      record: "Cartão Azul",
      version: 3,
      create: "Nova dívida",
      name: "Nome da dívida",
      fill: async () => {
        await type("Saldo devedor em reais", "100");
        await type("Taxa de juros ao mês (%)", "1");
        await type("Pagamento por mês em reais", "10");
      },
    },
    {
      path: "loans",
      page: <DebtsPage />,
      record: "Carro",
      version: 2,
      create: "Novo empréstimo",
      name: "Nome",
      fill: async () => {
        await type("Valor da parcela em reais", "100");
        await press("Continuar");
        await type("Total de parcelas", "10");
        await userEvent.type(screen.getByLabelText("Vencimento da próxima parcela"), "2027-01-31");
      },
    },
    {
      path: "assets",
      page: <NetWorthPage />,
      record: "Carro",
      version: 4,
      create: "Novo bem",
      name: "Nome do bem",
      fill: async () => {
        await userEvent.selectOptions(screen.getByLabelText("Tipo"), "Outro");
        await type("Valor estimado em reais", "100");
      },
    },
  ];
  const failOnce = (path: string, whenFailing: () => void = () => {}) => {
    const bodies: Record<string, unknown>[] = [];
    const answer = async ({ request }: { request: Request }) => {
      bodies.push((await request.json()) as Record<string, unknown>);
      if (bodies.length > 1) return HttpResponse.json({ data: loan("Salvo") }, { status: successOf(request) });
      whenFailing();
      return refuse(429, "rate_limited");
    };
    server.use(http.post(`${inBook}/${path}`, answer), http.put(`${inBook}/${path}/:id`, answer));
    return bodies;
  };

  it.each(forms)("sends the version that was opened, after a reload behind the sheet: $path", async (form) => {
    const bodies = failOnce(form.path, () => {
      debts = debts.map((one) => ({ ...one, version: 99, name: `${one.name} mudou` }));
      loans = loans.map((one) => ({ ...one, version: 99, name: `${one.name} mudou` }));
      assets = assets.map((one) => ({ ...one, version: 99, name: `${one.name} mudou` }));
    });
    open(form.page);
    await press(form.record);
    await type(form.name, "Outro nome");
    await press("Salvar");
    expect(await screen.findByRole("dialog", { name: `${form.record} mudou` })).toBeInTheDocument();
    await press("Salvar");
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies.map(({ version }) => version)).toEqual([form.version, form.version]);
  });

  it.each(forms)("repeats the action_id when the same record is sent again: $path", async (form) => {
    const bodies = failOnce(form.path);
    open(form.page);
    await userEvent.click((await screen.findAllByRole("button", { name: form.create }))[0]);
    await type(form.name, "Novo registro");
    await form.fill();
    await pressReady("Salvar");
    expect(await screen.findByText(/^Muitas tentativas/)).toBeInTheDocument();
    await press("Salvar");
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[0].action_id).toEqual(expect.any(String));
    expect(bodies[1]).toEqual(bodies[0]);
  });
});
