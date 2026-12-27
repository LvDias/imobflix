import { QueryClientProvider, type QueryClient } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import type { components } from "@/lib/api/schema";
import { downloadCsv } from "@/lib/formula/csv";
import { server } from "@/test/server";
import { CashFlowPage } from "./cash-flow-page";
import { OverviewPage } from "./overview-page";

type Schemas = components["schemas"];

vi.mock("@/lib/formula/csv", async (load) => ({ ...(await load<typeof import("@/lib/formula/csv")>()), downloadCsv: vi.fn() }));

vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro",
  useSearchParams: () => new URLSearchParams(),
}));

const both = (counted: number, settled = counted) => ({ counted, settled });
const zeros: Schemas["StatementDto"] = {
  income: both(0),
  expense: both(0),
  result: both(0),
  investment: both(0),
  redemption: both(0),
  contribution: both(0),
  withdrawal: both(0),
  balance: both(0),
  accumulated: both(0),
};
const december: Schemas["StatementDto"] = {
  income: both(1_000_000, 900_000),
  expense: both(320_000, 290_000),
  result: both(680_000, 610_000),
  investment: both(100_000),
  redemption: both(50_000, 40_000),
  contribution: both(20_000),
  withdrawal: both(700_000),
  balance: both(-50_000, -130_000),
  accumulated: both(150_000, 70_000),
};

let summary: Schemas["SummaryDto"];
let cashFlow: Schemas["CashFlowDto"];
let books: Schemas["BookDto"][];
let permissions: string[];
let answerCommissions: () => Response | Promise<Response>;
let wide = true;
let client: QueryClient;
const requests: string[] = [];
const reads = { books: 0, commissions: 0 };
const business: Schemas["BookDto"] = { id: "empresa", name: "Empresa Exemplo", kind: "business", version: 1 };
const personal: Schemas["BookDto"] = { id: "pessoal", name: "Pessoal Exemplo", kind: "personal", version: 1 };
const toReview = (to_review: number) => () =>
  HttpResponse.json({ data: [], meta: { page: 1, per_page: 1, total: to_review }, counts: { to_review, issues: 3 } });

function category(index: number, counted: number, group: Schemas["EntryGroupDto"] = "expense"): Schemas["CategoryTotalDto"] {
  return { category_id: `c${index}`, name: `Categoria ${index}`, group, totals: both(counted) };
}

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  wide = true;
  requests.length = 0;
  Object.assign(reads, { books: 0, commissions: 0 });
  books = [business];
  permissions = ["finance:access"];
  answerCommissions = toReview(0);
  vi.spyOn(window, "matchMedia").mockImplementation(
    () => Object.assign(new EventTarget(), { matches: wide }) as unknown as MediaQueryList,
  );
  const opening_balance: Schemas["OpeningBalanceDto"] = { year: 2026, source: "carried", amount: both(200_000), version: null };
  summary = {
    has_entries: true,
    opening_balance,
    month: { statement: december, categories: [category(1, 240_000), category(2, 80_000), category(9, 1_000_000, "income")] },
    year: { statement: december, categories: [] },
  };
  cashFlow = {
    opening_balance,
    months: Array.from({ length: 12 }, (_, index) => ({ month: index + 1, statement: index === 11 ? december : zeros })),
    year: december,
  };
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({ data: { id: "ana", workspace: { id: "conta", role: "owner", permissions } } }),
    ),
    http.get("*/api/finance/books", () => {
      reads.books += 1;
      return HttpResponse.json({ data: books });
    }),
    http.get("*/api/finance/commissions", () => {
      reads.commissions += 1;
      return answerCommissions();
    }),
    http.get("*/api/finance/books/:book/summary", ({ request }) => {
      requests.push(new URL(request.url).search);
      return HttpResponse.json({ data: summary });
    }),
    http.get("*/api/finance/books/:book/cash-flow", () => HttpResponse.json({ data: cashFlow })),
  );
  return () => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  };
});

function open(page: React.ReactElement, search = "?livro=empresa") {
  client = createQueryClient();
  render(
    <QueryClientProvider client={client}>
      <NuqsTestingAdapter searchParams={search} hasMemory>
        {page}
      </NuqsTestingAdapter>
    </QueryClientProvider>,
  );
}

const spoken = (name: string) => new RegExp(`^${name.replace("$", "\\$").replaceAll(" ", "\\s*")}$`);
const params = (link: HTMLElement) => {
  const { pathname, searchParams } = new URL(link.getAttribute("href") ?? "", "http://localhost");
  return { pathname, ...Object.fromEntries(searchParams) };
};
const line = (table: HTMLElement, name: RegExp) =>
  within(within(table).getByRole("rowheader", { name }).closest("tr")!)
    .getAllByRole("cell")
    .map((cell) => cell.textContent);

const openRows = async () => userEvent.click(await screen.findByRole("button", { name: "Abrir tudo" }));
const row = (name: RegExp) => screen.findByRole("button", { name });

describe("OverviewPage", () => {
  it("says the result of each block in its closed row, and why a balance is not the one above", async () => {
    open(<OverviewPage />);
    expect(await row(/^Dezembro de 2026 Saldo com o que está aguardando: −?R\$ [\d.,]+$/)).toHaveAttribute("aria-expanded", "false");
    expect(await row(/^Ano de 2026 Saldo/)).toBeInTheDocument();
    expect(await row(/^Gastos por categoria Maior: Categoria 1, R\$ 2\.400,00$/)).toBeInTheDocument();
    expect(await row(/^Receitas e gastos por mês 2026$/)).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    const settled = Object.fromEntries(Object.keys(december).map((key) => [key, both(130_000)])) as typeof december;
    summary.month.statement = settled;
    await act(() => client.invalidateQueries());
    expect(await row(/^Dezembro de 2026 Saldo: R\$ 1\.300,00$/)).toBeInTheDocument();
    // As much waits to come in as to go out: the two balances are the same, and it is not all settled.
    const waiting = { counted: 230_000, settled: 130_000 };
    summary.month.statement = { ...settled, income: waiting, expense: waiting };
    await act(() => client.invalidateQueries());
    expect(await row(/^Dezembro de 2026 Saldo com o que está aguardando: R\$ 1\.300,00$/)).toBeInTheDocument();
  });

  it("reads the year of the chart only for who opens it", async () => {
    const reads = vi.fn();
    server.use(
      http.get("*/api/finance/books/:book/cash-flow", () => {
        reads();
        return HttpResponse.json({ data: cashFlow });
      }),
    );
    open(<OverviewPage />);
    const chart = await row(/^Receitas e gastos por mês/);
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(reads).not.toHaveBeenCalled();
    await userEvent.click(chart);
    await waitFor(() => expect(reads).toHaveBeenCalledTimes(1));
    expect(await screen.findByRole("button", { name: "Ver em tabela" })).toBeInTheDocument();
  });

  it("keeps a row open when the month changes", async () => {
    open(<OverviewPage />);
    await userEvent.click(await row(/^Dezembro de 2026/));
    await userEvent.click(screen.getByRole("button", { name: "Mês anterior" }));
    expect(await screen.findByRole("table", { name: "Novembro de 2026" })).toBeInTheDocument();
    expect(await row(/^Novembro de 2026/)).toHaveAttribute("aria-expanded", "true");
  });

  it("says in one line what had no movement", async () => {
    summary.month.statement = { ...december, redemption: both(0), contribution: both(0) };
    open(<OverviewPage />);
    await openRows();
    const month = await screen.findByRole("table", { name: "Dezembro de 2026" });
    expect(within(month).queryByRole("rowheader", { name: /^(Resgates|Aportes)/ })).not.toBeInTheDocument();
    expect(within(month).getByRole("rowheader", { name: /^Investimentos/ })).toBeInTheDocument();
    expect(month.closest("section")).toHaveTextContent("Sem movimento: Resgates, Aportes.");
  });

  it("adds up the month line by line, with the redemption outside the result", async () => {
    open(<OverviewPage />);
    await openRows();
    const month = await screen.findByRole("table", { name: "Dezembro de 2026" });
    const labels = within(month).getAllByRole("rowheader").map((header) => header.getAttribute("abbr"));
    expect(labels).toEqual([
      "Receitas", "Gastos", "Resultado", "Investimentos", "Resgates", "Aportes", "Retiradas", "Saldo do mês", "Saldo acumulado",
    ]);
    expect(within(month).getByRole("link", { name: spoken("Gastos, total, menos R$ 3.200,00, ver lançamentos") })).toBeInTheDocument();
    expect(within(month).getByRole("link", { name: spoken("Resgates, efetivado, mais R$ 400,00, ver lançamentos") })).toBeInTheDocument();
    expect(within(month).getByRole("link", { name: spoken("Resultado, total, R$ 6.800,00, ver lançamentos") })).toBeInTheDocument();
    expect(within(month).getByRole("link", { name: spoken("Saldo do mês, efetivado, menos R$ 1.300,00, ver lançamentos") })).toBeInTheDocument();
    expect(requests).toEqual(["?year=2026&month=12"]);
  });

  it("leads each number to the entries that form it", async () => {
    open(<OverviewPage />);
    await openRows();
    const month = await screen.findByRole("table", { name: "Dezembro de 2026" });
    const year = screen.getByRole("table", { name: "Ano de 2026" });
    const base = { pathname: "/financeiro/lancamentos", livro: "empresa", ano: "2026" };
    const link = (table: HTMLElement, name: RegExp) => params(within(table).getByRole("link", { name }));
    expect(link(month, /^Resgates, total/)).toEqual({ ...base, mes: "12", grupo: "resgate", situacao: "contados" });
    expect(link(month, /^Resultado, efetivado/)).toEqual({ ...base, mes: "12", grupo: "receita,gasto", situacao: "efetivado" });
    expect(link(month, /^Saldo do mês, total/)).toEqual({ ...base, mes: "12", situacao: "contados" });
    expect(link(year, /^Retiradas, total/)).toEqual({ ...base, mes: "todos", grupo: "retirada", situacao: "contados" });
    expect(link(month, /^Saldo acumulado, efetivado/)).toEqual({
      pathname: "/financeiro/fluxo-de-caixa", livro: "empresa", ano: "2026", valores: "efetivado",
    });
    expect(params(screen.getByRole("link", { name: spoken("Categoria 1, total, R$ 2.400,00, ver lançamentos") }))).toEqual({
      ...base, mes: "12", categoria: "c1", situacao: "contados",
    });
  });

  it.each([
    ["typed", "Informado por você."],
    ["carried", "Veio do saldo de dezembro de 2025."],
    ["zero", "Sem saldo anterior: a conta parte de zero."],
  ] as const)("says that the opening balance is %s", async (source, text) => {
    summary.opening_balance.source = source;
    open(<OverviewPage />);
    await openRows();
    const year = await screen.findByRole("table", { name: "Ano de 2026" });
    expect(line(year, /^Saldo inicial/)).toEqual(["R$ 2.000,00", "R$ 2.000,00"]);
    expect(within(year).getByText(text, { exact: false })).toBeInTheDocument();
    const month = screen.getByRole("table", { name: "Dezembro de 2026" });
    // Who opens only the month has to know that the accumulated balance started from nothing.
    for (const table of source === "zero" ? [year, month] : [year]) {
      expect(within(table).getByText(text, { exact: false })).toBeInTheDocument();
      expect(params(within(table).getByRole("link", { name: spoken("Alterar saldo inicial de 2026") }))).toMatchObject({
        pathname: "/financeiro/ajustes", secao: "saldo-inicial", livro: "empresa",
      });
    }
    if (source !== "zero") expect(within(month).queryByRole("link", { name: /Alterar/ })).not.toBeInTheDocument();
  });

  it("shows only expenses by category, with the share cut and the rest under Outras", async () => {
    summary.month.categories = [...Array.from({ length: 10 }, (_, index) => category(index + 1, 32_000)), category(11, 5, "income")];
    open(<OverviewPage />);
    await openRows();
    const block = (await screen.findByRole("heading", { name: "Gastos por categoria" })).closest("section")!;
    expect(within(block).getByText("Outras (2)").closest("summary")).toHaveTextContent("R$ 640,00");
    expect(within(block).getByText("Outras (2)").closest("summary")).toHaveTextContent("20,0%");
    expect(within(block).queryByText("Categoria 11")).not.toBeInTheDocument();
    expect(within(block).getByText("Categoria 10").closest("details")).not.toHaveAttribute("open");
  });

  it("leads to the sheets of Lançamentos, in the same book and month", async () => {
    open(<OverviewPage />, "?livro=empresa&ano=2026&mes=9");
    const address = "/financeiro/lancamentos?livro=empresa&ano=2026&mes=9&novo=";
    expect(await screen.findByRole("link", { name: "Novo lançamento" })).toHaveAttribute("href", `${address}1`);
    expect(screen.getByRole("link", { name: "Mais ações" })).toHaveAttribute("href", `${address}acoes`);
    expect(screen.getByRole("link", { name: "Importar extrato, OFX ou CSV" })).toHaveAttribute(
      "href",
      "/financeiro/importar?livro=empresa&ano=2026&mes=9",
    );
  });

  it("keeps the statement of a book without entries and offers how to start", async () => {
    summary = { ...summary, has_entries: false, month: { statement: zeros, categories: [] } };
    open(<OverviewPage />);
    await openRows();
    expect(await screen.findByText("Este livro ainda está vazio")).toBeInTheDocument();
    expect(params(screen.getByRole("link", { name: "Importar extrato" })).pathname).toBe("/financeiro/importar");
    expect(screen.getByRole("table", { name: "Dezembro de 2026" })).toBeInTheDocument();
    expect(screen.getByText("Nenhum gasto neste mês.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Receitas e gastos por mês")).not.toBeInTheDocument());
  });

  it("fails once for the summary and keeps the chart", async () => {
    server.use(http.get("*/api/finance/books/empresa/summary", () => new HttpResponse(null, { status: 403 })));
    open(<OverviewPage />);
    expect(await screen.findAllByText("Não foi possível carregar o resumo.")).toHaveLength(1);
    await userEvent.click(await row(/^Receitas e gastos por mês/));
    expect(await screen.findByRole("button", { name: "Ver em tabela" })).toBeInTheDocument();
  });

  it("fails once also when access is refused after the summary was on screen", async () => {
    open(<OverviewPage />);
    await openRows();
    await screen.findByRole("table", { name: "Dezembro de 2026" });
    server.use(http.get("*/api/finance/books/empresa/summary", () => new HttpResponse(null, { status: 403 })));
    await act(() => client.refetchQueries({ queryKey: ["finance", "empresa", "summary"] }));
    expect(await screen.findAllByText("Não foi possível carregar o resumo.")).toHaveLength(1);
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("never leaves the old month under a failure of the new one", async () => {
    open(<OverviewPage />);
    await openRows();
    await screen.findByRole("table", { name: "Dezembro de 2026" });
    server.use(http.get("*/api/finance/books/empresa/summary", () => new HttpResponse(null, { status: 403 })));
    await userEvent.click(screen.getByRole("button", { name: "Mês anterior" }));
    expect(await screen.findAllByText("Não foi possível carregar o resumo.")).toHaveLength(1);
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Mês anterior" })).toHaveFocus();
  });

  it("turns a lost book into one message, without numbers", async () => {
    open(<OverviewPage />);
    await openRows();
    await screen.findByRole("table", { name: "Dezembro de 2026" });
    server.use(http.get("*/api/finance/books/empresa/*", () => new HttpResponse(null, { status: 404 })));
    await act(() => client.refetchQueries({ queryKey: ["finance", "empresa"] }));
    expect(await screen.findAllByText("Livro não encontrado")).toHaveLength(1);
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("does not say that a year with only contributions has no entries", async () => {
    const statement = { ...zeros, contribution: both(20_000), balance: both(20_000) };
    cashFlow = { ...cashFlow, months: cashFlow.months.map(({ month }) => ({ month, statement })) };
    open(<OverviewPage />);
    await openRows();
    expect(await screen.findByText("Sem receitas nem gastos em 2026.")).toBeInTheDocument();
  });

  it("reads total and settled together on the phone", async () => {
    wide = false;
    open(<OverviewPage />);
    await openRows();
    const section = (await screen.findByRole("heading", { name: "Dezembro de 2026" })).closest("section")!;
    expect(within(section).queryByRole("table")).not.toBeInTheDocument();
    expect(within(section).getByText("Gastos").closest("div")).toHaveTextContent(/R\$ 3\.200,00.*Efetivado: .*R\$ 2\.900,00/);
  });
});

describe("income of the month", () => {
  const base = { pathname: "/financeiro/lancamentos", livro: "empresa", ano: "2026", grupo: "receita" };
  const yearLink = /^Ver tudo o que falta receber/;

  it("says how much came in and how much is missing, each leading to its entries", async () => {
    summary.month.statement = { ...december, income: both(1_510_000, 1_210_000) };
    summary.year.statement = { ...december, income: both(9_000_000, 8_100_000) };
    open(<OverviewPage />);
    const settled = await screen.findByRole("link", {
      name: spoken("Recebido em dezembro de 2026, R$ 12.100,00, ver lançamentos"),
    });
    const pending = screen.getByRole("link", {
      name: spoken("Ainda a receber em dezembro de 2026, R$ 3.000,00, ver lançamentos"),
    });
    expect(params(settled)).toEqual({ ...base, mes: "12", situacao: "efetivado" });
    expect(params(pending)).toEqual({ ...base, mes: "12", situacao: "aguardando" });
    expect(settled.closest("dl")).not.toHaveTextContent("+");
    const year = screen.getByRole("link", { name: "Ver tudo o que falta receber em 2026 (R$ 9.000,00)" });
    expect(params(year)).toEqual({ ...base, mes: "todos", situacao: "aguardando" });
  });

  it.each([
    ["Sobrou", 130_000, "O que sobrou é o Saldo do mês só com o que já foi efetivado: as entradas menos as saídas."],
    ["Faltou", -130_000, "O que faltou é o Saldo do mês só com o que já foi efetivado: as saídas passaram das entradas."],
  ])("says how much was left over by the settled balance, not by the result: %s", async (word, settled, help) => {
    summary.month.statement = { ...december, balance: both(999_900, settled) };
    open(<OverviewPage />);
    const link = await screen.findByRole("link", {
      name: spoken(`${word} em dezembro de 2026, R$ 1.300,00, ver lançamentos`),
    });
    expect(params(link)).toEqual({
      pathname: base.pathname,
      livro: "empresa",
      ano: "2026",
      mes: "12",
      situacao: "efetivado",
    });
    expect(
      screen.getByText(`${help} Não é o saldo do banco: a compra no cartão só conta quando a fatura é paga.`),
    ).toBeInTheDocument();
  });

  it("says which expenses still wait, only when there are some", async () => {
    open(<OverviewPage />);
    const link = await screen.findByRole("link", { name: "Gastos aguardando: R$ 300,00" });
    expect(params(link)).toEqual({ ...base, mes: "12", grupo: "gasto", situacao: "aguardando" });
    summary.month.statement = { ...december, expense: both(320_000) };
    await act(() => client.invalidateQueries());
    await waitFor(() => expect(link).not.toBeInTheDocument());
  });

  it("shows zeros in a month without income, and no link in a year with nothing to receive", async () => {
    summary.month.statement = zeros;
    summary.year.statement = { ...december, income: both(500_000) };
    open(<OverviewPage />);
    for (const label of ["Recebido", "Ainda a receber", "Sobrou"]) {
      const name = spoken(`${label} em dezembro de 2026, R$ 0,00, ver lançamentos`);
      expect(await screen.findByRole("link", { name })).toBeInTheDocument();
    }
    expect(screen.queryByRole("link", { name: yearLink })).not.toBeInTheDocument();
  });

  it.each([
    ["2027-01-01T02:59:00Z", "", null],
    ["2027-01-01T03:00:00Z", "", "2026"],
    ["2027-01-05T15:00:00Z", "", "2026"],
    ["2027-04-01T02:59:00Z", "", "2026"],
    ["2027-04-01T03:00:00Z", "", null],
    ["2027-01-05T15:00:00Z", "&ano=2026&mes=12", null],
  ])("at %s, with '%s', leads to what was left waiting in %s", async (now, search, year) => {
    vi.setSystemTime(new Date(now));
    summary.year.statement = zeros;
    open(<OverviewPage />, `?livro=empresa${search}`);
    await screen.findByText(/^Ainda a receber em/, { selector: "dt" });
    const link = screen.queryByRole("link", { name: /^Ver se ficou algo a receber ou a pagar/ });
    if (!year) return expect(link).not.toBeInTheDocument();
    expect(link).toHaveTextContent(`Ver se ficou algo a receber ou a pagar em ${year}`);
    expect(params(link!)).toEqual({
      pathname: "/financeiro/lancamentos",
      livro: "empresa",
      ano: year,
      mes: "todos",
      situacao: "aguardando",
    });
  });

  it("stays out of a book that never had an entry", async () => {
    summary = { ...summary, has_entries: false };
    open(<OverviewPage />);
    await screen.findByText("Este livro ainda está vazio");
    expect(screen.queryByText(/^Recebido em/)).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: yearLink })).not.toBeInTheDocument();
  });

  it("stays out when the summary fails", async () => {
    server.use(http.get("*/api/finance/books/empresa/summary", () => new HttpResponse(null, { status: 403 })));
    open(<OverviewPage />);
    expect(await screen.findAllByText("Não foi possível carregar o resumo.")).toHaveLength(1);
    expect(screen.queryByText(/^Recebido em/)).not.toBeInTheDocument();
  });

  it("names the month of the numbers on screen while the next one loads", async () => {
    open(<OverviewPage />);
    await screen.findByText("Recebido em dezembro de 2026");
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(
      http.get("*/api/finance/books/empresa/summary", () => held.then(() => HttpResponse.json({ data: summary }))),
    );
    await userEvent.click(screen.getByRole("button", { name: "Mês anterior" }));
    const link = screen.getByRole("link", { name: /^Recebido em dezembro de 2026/ });
    expect(params(link)).toMatchObject({ mes: "12" });
    release();
    expect(await screen.findByText("Recebido em novembro de 2026")).toBeInTheDocument();
  });
});

describe("commissions to review", () => {
  const settle = async () => {
    await screen.findByText("Recebido em dezembro de 2026");
    await waitFor(() => expect(client.isFetching()).toBe(0));
  };

  it.each([
    [1, "1 comissão a revisar ainda não entra em nenhum livro."],
    [2, "2 comissões a revisar ainda não entram em nenhum livro."],
  ])("warns about %i with the reading of the menu", async (count, text) => {
    answerCommissions = toReview(count);
    open(<OverviewPage />);
    const note = await screen.findByRole("note");
    expect(within(note).getByText(text)).toBeInTheDocument();
    const link = within(note).getByRole("link", { name: "Revisar comissões" });
    expect(params(link).pathname).toBe("/financeiro/comissoes");
    await settle();
    expect(reads).toEqual({ books: 1, commissions: 1 });
  });

  it("warns in a personal book who has no company book", async () => {
    books = [personal];
    permissions = ["finance:access", "finance:manage"];
    answerCommissions = toReview(1);
    open(<OverviewPage />, "?livro=pessoal");
    expect(await screen.findByRole("note")).toBeInTheDocument();
  });

  it("does not warn in a personal book who also has a company one", async () => {
    books = [business, personal];
    answerCommissions = toReview(1);
    open(<OverviewPage />, "?livro=pessoal");
    await settle();
    expect(reads.commissions).toBe(1);
    expect(screen.queryByRole("note")).not.toBeInTheDocument();
  });

  it("does not ask for the commissions of who cannot see them", async () => {
    books = [personal];
    answerCommissions = toReview(1);
    open(<OverviewPage />, "?livro=pessoal");
    await settle();
    expect(reads.commissions).toBe(0);
    expect(screen.queryByRole("note")).not.toBeInTheDocument();
  });

  it.each([
    ["with nothing to review", toReview(0)],
    ["when the reading fails", () => new HttpResponse(null, { status: 403 })],
  ])("says nothing %s", async (_, answer) => {
    answerCommissions = answer;
    open(<OverviewPage />);
    await settle();
    expect(reads.commissions).toBe(1);
    expect(screen.queryByRole("note")).not.toBeInTheDocument();
  });

  it("says nothing while the count loads", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    answerCommissions = () => held.then(toReview(1));
    open(<OverviewPage />);
    await screen.findByText("Recebido em dezembro de 2026");
    expect(screen.queryByRole("note")).not.toBeInTheDocument();
    release();
    expect(await screen.findByRole("note")).toBeInTheDocument();
  });

  it("says nothing when a later reading fails", async () => {
    answerCommissions = toReview(1);
    open(<OverviewPage />);
    await screen.findByRole("note");
    answerCommissions = () => new HttpResponse(null, { status: 403 });
    await act(() => client.refetchQueries({ queryKey: ["finance", "commission-count"] }));
    await waitFor(() => expect(screen.queryByRole("note")).not.toBeInTheDocument());
  });
});

describe("CashFlowPage", () => {
  it("shows opening balance, twelve months and the year, and marks the current month", async () => {
    open(<CashFlowPage />);
    const table = await screen.findByRole("table");
    const names = within(table).getAllByRole("rowheader").map((header) => header.textContent);
    expect(names).toHaveLength(14);
    expect(names[0]).toBe("Saldo inicial");
    expect(names[12]).toBe("Dezembro, ver resumo (mês atual)");
    expect(names[13]).toBe("Total do ano");
    expect(line(table, /^Dezembro/)).toEqual([
      "−menos R$ 500,00", "R$ 1.500,00", "+mais R$ 10.000,00", "−menos R$ 3.200,00", "R$ 6.800,00",
      "−menos R$ 1.000,00", "+mais R$ 500,00", "+mais R$ 200,00", "−menos R$ 7.000,00",
    ]);
    expect(params(screen.getByRole("link", { name: "Março, ver resumo" }))).toEqual({
      pathname: "/financeiro", livro: "empresa", ano: "2026", mes: "3",
    });
    expect(screen.getByText(/Cobranças ainda não pagas e comissões a revisar não aparecem aqui/)).toBeInTheDocument();
  });

  it("changes table, caption and chart to the settled part", async () => {
    open(<CashFlowPage />);
    await userEvent.click(await screen.findByRole("radio", { name: "Só efetivado" }));
    const table = screen.getByRole("table");
    expect(line(table, /^Dezembro/)[1]).toBe("R$ 700,00");
    expect(within(table).getByText("Fluxo de caixa de 2026: só o que foi efetivado.")).toBeInTheDocument();
  });

  it.each([true, false])("downloads the table with the part that was chosen (wide: %s)", async (isWide) => {
    wide = isWide;
    open(<CashFlowPage />);
    const file = async () => {
      await userEvent.click(await screen.findByRole("button", { name: "Baixar em planilha" }));
      const [name, content] = vi.mocked(downloadCsv).mock.lastCall!;
      expect(name).toBe("imobflix-fluxo-de-caixa-de-2026.csv");
      return content.slice(1, -2).split("\r\n");
    };
    const total = await file();
    const months = total.slice(2, 14);
    expect(total.slice(0, 3)).toEqual([
      '"Mês";"Saldo do mês";"Acumulado";"Receitas";"Gastos";"Resultado";"Investimentos";"Resgates";"Aportes";"Retiradas"',
      '"Saldo inicial";;2000,00;;;;;;;',
      '"Janeiro";0,00;0,00;0,00;0,00;0,00;0,00;0,00;0,00;0,00',
    ]);
    expect(months).toHaveLength(12);
    const numbers = "-500,00;1500,00;10000,00;-3200,00;6800,00;-1000,00;500,00;200,00;-7000,00";
    expect(months[11]).toBe(`"Dezembro";${numbers}`);
    expect(total.slice(14)).toEqual([
      `"Total do ano";${numbers}`,
      "",
      '"Período: 2026."',
      '"Total, com o efetivado e o que está aguardando."',
      '"Livro: Empresa Exemplo"',
    ]);

    await userEvent.click(screen.getByRole("radio", { name: "Só efetivado" }));
    const settled = await file();
    expect(settled[1]).toBe('"Saldo inicial";;2000,00;;;;;;;');
    expect(settled[13]).toBe('"Dezembro";-1300,00;700,00;9000,00;-2900,00;6100,00;-1000,00;400,00;200,00;-7000,00');
    expect(settled).toContain('"Só o efetivado."');
  });

  it("replaces the chart of a year without entries and keeps the table", async () => {
    cashFlow = { ...cashFlow, months: cashFlow.months.map(({ month }) => ({ month, statement: zeros })), year: zeros };
    open(<CashFlowPage />);
    expect(await screen.findByText("Sem lançamentos em 2026.")).toBeInTheDocument();
    for (const [name, path] of [["Novo lançamento", "/financeiro/lancamentos?"], ["Importar extrato", "/financeiro/importar"]]) {
      expect(screen.getByRole("link", { name }).getAttribute("href")).toContain(path);
    }
    expect(screen.getByRole("table")).toBeInTheDocument();
  });

  it("opens the current month on the phone, with the part that was chosen", async () => {
    wide = false;
    open(<CashFlowPage />, "?livro=empresa&valores=efetivado");
    const current = await screen.findByRole("button", { name: /^Dezembro/ });
    expect(current).toHaveAttribute("aria-expanded", "true");
    expect(current).toHaveTextContent("Acumulado R$ 700,00");
    const details = current.closest("li")!;
    const redemptions = within(details).getByText("Resgates").closest("div");
    expect(redemptions).toHaveTextContent(/^Resgates.*R\$ 400,00$/);
    expect(redemptions).not.toHaveTextContent("500,00");
    expect(within(details).queryByText(/^Efetivado:/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Total" }));
    expect(redemptions).toHaveTextContent(/R\$ 500,00Efetivado: .*R\$ 400,00/);
    const january = screen.getByRole("button", { name: /^Janeiro/ });
    expect(january).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(january);
    expect(screen.getByRole("link", { name: "Ver resumo de janeiro" })).toBeInTheDocument();
  });

  it("says what failed", async () => {
    server.use(http.get("*/api/finance/books/empresa/cash-flow", () => new HttpResponse(null, { status: 403 })));
    open(<CashFlowPage />);
    expect(await screen.findByText("Não foi possível carregar o fluxo de caixa.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Baixar em planilha" })).not.toBeInTheDocument();
  });
});
