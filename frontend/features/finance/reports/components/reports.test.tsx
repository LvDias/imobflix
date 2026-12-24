import { QueryClientProvider, type QueryClient } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { CashFlowPage } from "./cash-flow-page";
import { OverviewPage } from "./overview-page";

type Schemas = components["schemas"];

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
let wide = true;
let client: QueryClient;
const requests: string[] = [];

function category(index: number, counted: number, group: Schemas["EntryGroupDto"] = "expense"): Schemas["CategoryTotalDto"] {
  return { category_id: `c${index}`, name: `Categoria ${index}`, group, totals: both(counted) };
}

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  wide = true;
  requests.length = 0;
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
      HttpResponse.json({ data: { id: "ana", workspace: { id: "conta", role: "owner", permissions: ["finance:access"] } } }),
    ),
    http.get("*/api/finance/books", () =>
      HttpResponse.json({ data: [{ id: "empresa", name: "Empresa Exemplo", kind: "business", version: 1 }] }),
    ),
    http.get("*/api/finance/books/empresa/summary", ({ request }) => {
      requests.push(new URL(request.url).search);
      return HttpResponse.json({ data: summary });
    }),
    http.get("*/api/finance/books/empresa/cash-flow", () => HttpResponse.json({ data: cashFlow })),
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

describe("OverviewPage", () => {
  it("adds up the month line by line, with the redemption outside the result", async () => {
    open(<OverviewPage />);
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
    const year = await screen.findByRole("table", { name: "Ano de 2026" });
    expect(line(year, /^Saldo inicial/)).toEqual(["R$ 2.000,00", "R$ 2.000,00"]);
    expect(within(year).getByText(text, { exact: false })).toBeInTheDocument();
    expect(params(screen.getByRole("link", { name: spoken("Alterar saldo inicial de 2026") }))).toMatchObject({
      pathname: "/financeiro/ajustes", secao: "saldo-inicial", livro: "empresa",
    });
  });

  it("shows only expenses by category, with the share cut and the rest under Outras", async () => {
    summary.month.categories = [...Array.from({ length: 10 }, (_, index) => category(index + 1, 32_000)), category(11, 5, "income")];
    open(<OverviewPage />);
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
    expect(await screen.findByRole("heading", { name: "Receitas e gastos por mês" })).toBeInTheDocument();
  });

  it("fails once also when access is refused after the summary was on screen", async () => {
    open(<OverviewPage />);
    await screen.findByRole("table", { name: "Dezembro de 2026" });
    server.use(http.get("*/api/finance/books/empresa/summary", () => new HttpResponse(null, { status: 403 })));
    await act(() => client.refetchQueries({ queryKey: ["finance", "empresa", "summary"] }));
    expect(await screen.findAllByText("Não foi possível carregar o resumo.")).toHaveLength(1);
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("never leaves the old month under a failure of the new one", async () => {
    open(<OverviewPage />);
    await screen.findByRole("table", { name: "Dezembro de 2026" });
    server.use(http.get("*/api/finance/books/empresa/summary", () => new HttpResponse(null, { status: 403 })));
    await userEvent.click(screen.getByRole("button", { name: "Mês anterior" }));
    expect(await screen.findAllByText("Não foi possível carregar o resumo.")).toHaveLength(1);
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Mês anterior" })).toHaveFocus();
  });

  it("turns a lost book into one message, without numbers", async () => {
    open(<OverviewPage />);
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
    expect(await screen.findByText("Sem receitas nem gastos em 2026.")).toBeInTheDocument();
  });

  it("reads total and settled together on the phone", async () => {
    wide = false;
    open(<OverviewPage />);
    const section = (await screen.findByRole("heading", { name: "Dezembro de 2026" })).closest("section")!;
    expect(within(section).queryByRole("table")).not.toBeInTheDocument();
    expect(within(section).getByText("Gastos").closest("div")).toHaveTextContent(/R\$ 3\.200,00.*Efetivado: .*R\$ 2\.900,00/);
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

  it("replaces the chart of a year without entries and keeps the table", async () => {
    cashFlow = { ...cashFlow, months: cashFlow.months.map(({ month }) => ({ month, statement: zeros })), year: zeros };
    open(<CashFlowPage />);
    expect(await screen.findByText("Sem lançamentos em 2026.")).toBeInTheDocument();
    for (const [name, path] of [["Novo lançamento", "/financeiro/lancamentos?"], ["Importar extrato", "/financeiro/importar"]]) {
      expect(screen.getByRole("link", { name }).getAttribute("href")).toContain(path);
    }
    expect(screen.getByRole("table")).toBeInTheDocument();
  });

  it("opens the current month on the phone, always with both parts", async () => {
    wide = false;
    open(<CashFlowPage />, "?livro=empresa&valores=efetivado");
    const current = await screen.findByRole("button", { name: /^Dezembro/ });
    expect(current).toHaveAttribute("aria-expanded", "true");
    expect(current).toHaveTextContent("Acumulado R$ 700,00");
    const details = current.closest("li")!;
    expect(within(details).getByText("Resgates").closest("div")).toHaveTextContent(/R\$ 500,00Efetivado: .*R\$ 400,00/);
    const january = screen.getByRole("button", { name: /^Janeiro/ });
    expect(january).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(january);
    expect(screen.getByRole("link", { name: "Ver resumo de janeiro" })).toBeInTheDocument();
  });

  it("says what failed", async () => {
    server.use(http.get("*/api/finance/books/empresa/cash-flow", () => new HttpResponse(null, { status: 403 })));
    open(<CashFlowPage />);
    expect(await screen.findByText("Não foi possível carregar o fluxo de caixa.")).toBeInTheDocument();
  });
});
