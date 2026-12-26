import { QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { successOf } from "@/test/contract";
import { server } from "@/test/server";
import { BudgetsPage } from "./budgets-page";
import { averageMonthsText, coveredText, percentageText, validityText } from "./texts";

type Schemas = components["schemas"];

vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro/metas",
  useSearchParams: () => new URLSearchParams(),
}));

const base = "*/api/finance/books";
const inBook = `${base}/empresa`;
const december = "?livro=empresa&ano=2026&mes=12";

const refuse = (status: number, code: string, message = "Recusado", field: string | null = null) =>
  HttpResponse.json({ error: { code, message, field } }, { status });

const spending = (id: string, name: string, counted: number, settled: number, is_category_removed = false) => ({
  category_id: id,
  name,
  counted,
  settled,
  is_category_removed,
});

const use = (id: string, name: string, more: Partial<Schemas["BudgetUseDto"]> = {}): Schemas["BudgetUseDto"] => ({
  budget: { id: `meta-${id}`, category_id: id, version: 3 },
  spending: spending(id, name, 84_000, 60_000),
  amount: 100_000,
  remaining: 16_000,
  percentage: "84.0",
  status: "attention",
  ...more,
});

const target: Schemas["ReserveTargetDto"] = {
  amount: 3_000_000,
  missing: 1_200_000,
  percentage: "60.0",
  average_expense: 500_000,
  complete_months: 12,
  covered_months: "3.5",
};

const category = (id: string, name: string, group: Schemas["EntryGroupDto"] = "expense") => ({ id, name, group, version: 1 });

let month: Schemas["BudgetMonthDto"];
let reserve: Schemas["ReserveDto"];
let categories: ReturnType<typeof category>[];
let sent: { method: string; path: string; body: unknown }[];

beforeEach(() => {
  sent = [];
  month = { amount: 100_000, counted: 84_000, budgets: [use("marketing", "Marketing")], without_budget: [] };
  reserve = { months: 6, version: null, saved: 1_800_000, target, missing_target: null };
  categories = [
    category("marketing", "Marketing"),
    category("lazer", "Lazer"),
    category("vendas", "Vendas diretas", "income"),
  ];
});

function open(search = december) {
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({ data: { id: "ana", workspace: { id: "w", role: "owner", permissions: ["finance:access"] } } }),
    ),
    http.get(base, () =>
      HttpResponse.json({
        data: [{ id: "empresa", name: "Empresa Exemplo", kind: "business", version: 1, member_ids: null }],
      }),
    ),
    http.get(`${inBook}/budgets`, () => HttpResponse.json({ data: month })),
    http.get(`${inBook}/reserve`, () => HttpResponse.json({ data: reserve })),
    http.get(`${inBook}/catalog`, () =>
      HttpResponse.json({ data: { accounts: [], cards: [], categories, subcategories: [], ids_with_entries: [] } }),
    ),
  );
  render(
    <QueryClientProvider client={createQueryClient()}>
      <NuqsTestingAdapter searchParams={search} hasMemory>
        <BudgetsPage />
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
}

const answer = (method: "post" | "put" | "delete", path: string, then: () => void | Response) =>
  server.use(
    http[method](`${inBook}/${path}`, async ({ request }) => {
      const text = await request.text();
      const url = new URL(request.url);
      sent.push({ method, path: url.pathname.split("/empresa/")[1] + url.search, body: text ? JSON.parse(text) : null });
      return then() ?? HttpResponse.json({ data: {} }, { status: successOf(request) });
    }),
  );

const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));
const save = (sheet: HTMLElement) => userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
const reserveCard = async () => {
  await screen.findByRole("button", { name: "Editar meta da reserva" });
  return screen.getByRole("region", { name: "Reserva" });
};

describe("goals of the month", () => {
  it("shows what was spent, the state of the API and what is left or exceeded", async () => {
    month.budgets = [
      use("lazer", "Lazer", {
        spending: spending("lazer", "Lazer", 125_075, 125_075, true),
        amount: 125_000,
        remaining: -75,
        percentage: "100.0",
        status: "exceeded",
      }),
      use("moradia", "Moradia", { remaining: 0, percentage: "100.0" }),
      use("marketing", "Marketing"),
      use("sistemas", "Sistemas", { percentage: "79.9", status: "within_limit" }),
    ];
    month.amount = 500_000;
    month.counted = 420_000;
    open();
    const list = (await screen.findByRole("link", { name: /^Lazer/ })).closest("ul")!;
    const [exceeded, exact, attention, within_limit] = within(list).getAllByRole("listitem");
    expect(exceeded).toHaveTextContent("R$ 0,75 acima da metaEstourou");
    expect(exceeded).toHaveTextContent("Categoria excluída");
    expect(exact).toHaveTextContent("Restam R$ 0,00Atenção");
    expect(within(exact).getByText(", 100,0%")).toHaveClass("sr-only");
    expect(attention).toHaveTextContent("R$ 840,00 de R$ 1.000,00");
    expect(attention).not.toHaveTextContent("Efetivado");
    expect(attention).toHaveTextContent("Restam R$ 160,00");
    expect(within_limit).not.toHaveTextContent("Dentro da meta");
    expect(screen.getByText(/^Gasto nas categorias com meta/)).toHaveTextContent("R$ 4.200,00 de R$ 5.000,00.");
    expect(within(attention).getByRole("link")).toHaveAttribute(
      "href",
      "/financeiro/lancamentos?livro=empresa&ano=2026&mes=12&categoria=marketing&situacao=contados",
    );
  });

  it("defines a goal from the open month on, only for expenses without one", async () => {
    open();
    await press("Definir meta");
    const sheet = await screen.findByRole("dialog", { name: "Definir meta" });
    const select = await within(sheet).findByLabelText("Categoria");
    expect(within(select).getAllByRole("option").map(({ textContent }) => textContent)).toEqual([
      "Escolha uma categoria",
      "Lazer",
    ]);
    expect(sheet).toHaveTextContent(
      "Vale a partir de dezembro de 2026, até você mudar. Os meses anteriores não mudam. Uma meta já definida para um mês seguinte continua valendo.",
    );
    await save(sheet);
    expect(await within(sheet).findAllByText("Preencha este campo.")).toHaveLength(2);
    await userEvent.selectOptions(select, "lazer");
    await userEvent.type(within(sheet).getByLabelText("Limite por mês, em reais"), "0");
    expect(await within(sheet).findByText("Informe um valor maior que zero.")).toBeInTheDocument();
    await userEvent.clear(within(sheet).getByLabelText("Limite por mês, em reais"));
    await userEvent.type(within(sheet).getByLabelText("Limite por mês, em reais"), "1.250,5");
    answer("post", "budgets", () => {
      month.budgets.push(use("lazer", "Lazer"));
    });
    await save(sheet);
    expect(await screen.findByText("Meta salva.")).toBeInTheDocument();
    expect(sent).toEqual([
      { method: "post", path: "budgets", body: { category: "lazer", amount: 125_050, year: 2026, month: 12 } },
    ]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("link", { name: /^Lazer/ })).toBeInTheDocument();
  });

  it("starts from a category without a goal and leaves the focus on the title", async () => {
    month = {
      amount: 0,
      counted: 0,
      budgets: [],
      without_budget: [spending("lazer", "Lazer", 9_000, 0), spending("antiga", "Antiga", 5_000, 5_000, true)],
    };
    open();
    expect(await screen.findByText("Nenhuma meta definida")).toBeInTheDocument();
    await userEvent.click(screen.getByText("Gastos sem meta (2)"));
    expect(screen.queryByRole("button", { name: "Definir meta para Antiga" })).not.toBeInTheDocument();
    await press("Definir meta para Lazer");
    const sheet = await screen.findByRole("dialog", { name: "Definir meta" });
    expect(await within(sheet).findByLabelText("Categoria")).toHaveValue("lazer");
    await userEvent.type(within(sheet).getByLabelText("Limite por mês, em reais"), "100");
    answer("post", "budgets", () => {
      month = { amount: 10_000, counted: 9_000, budgets: [use("lazer", "Lazer")], without_budget: [] };
    });
    await save(sheet);
    expect(await screen.findByText("Meta salva.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Metas do mês" })).toHaveFocus());
  });

  it("says when every expense category already has a goal", async () => {
    categories = [category("marketing", "Marketing")];
    open();
    await press("Definir meta");
    expect(await screen.findByText(/^Não há categoria de gasto sem meta em dezembro de 2026/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ir para categorias" })).toHaveAttribute(
      "href",
      "/financeiro/ajustes?livro=empresa&ano=2026&mes=12&secao=categorias",
    );
  });

  it("changes the amount from the month on and tells of a change that already exists", async () => {
    month.budgets[0].next_change_month = "2027-03";
    month.budgets[0].budget.external_reference = "Planilha, linha 4";
    open();
    await press("Editar meta de Marketing");
    const sheet = await screen.findByRole("dialog", { name: "Editar meta" });
    expect(within(sheet).queryByRole("combobox")).not.toBeInTheDocument();
    expect(sheet).toHaveTextContent("Já existe uma mudança em março de 2027, e ela continua valendo.");
    expect(sheet).toHaveTextContent("Referência externa: Planilha, linha 4");
    const amount = within(sheet).getByLabelText("Limite por mês, em reais");
    expect(amount).toHaveValue("1.000,00");
    await userEvent.clear(amount);
    await userEvent.type(amount, "2000");
    answer("put", "budgets/:id", () => refuse(409, "conflict"));
    await save(sheet);
    expect(await within(sheet).findByRole("button", { name: "Recarregar" })).toBeInTheDocument();
    expect(sent).toEqual([
      { method: "put", path: "budgets/meta-marketing", body: { version: 3, amount: 200_000, year: 2026, month: 12 } },
    ]);
  });

  it("asks before discarding a typed amount", async () => {
    open();
    await press("Editar meta de Marketing");
    await userEvent.type(await screen.findByLabelText("Limite por mês, em reais"), "1");
    await userEvent.keyboard("{Escape}");
    expect(await screen.findByRole("alertdialog")).toHaveTextContent("Descartar o que você digitou?");
  });

  it("removes the goal from the month on, after confirming", async () => {
    open();
    await press("Editar meta de Marketing");
    await press("Remover meta");
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a meta?" });
    expect(dialog).toHaveTextContent(
      "A categoria deixa de ser acompanhada a partir de dezembro de 2026. Os gastos continuam registrados.",
    );
    answer("delete", "budgets/:id", () => {
      month = { amount: 0, counted: 0, budgets: [], without_budget: [] };
    });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover meta" }));
    expect(await screen.findByText("Meta removida.")).toBeInTheDocument();
    expect(sent).toEqual([
      { method: "delete", path: "budgets/meta-marketing?version=3&year=2026&month=12", body: null },
    ]);
    expect(await screen.findByText("Nenhuma meta definida")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Metas do mês" })).toHaveFocus());
  });
});

describe("the month and the version of a sheet", () => {
  const amountIn = (sheet: HTMLElement) => within(sheet).getByLabelText("Limite por mês, em reais");
  const goToNovember = () => fireEvent.click(screen.getByRole("button", { name: "Mês anterior", hidden: true }));
  const actions = [
    {
      name: "define",
      button: "Definir meta",
      run: async (sheet: HTMLElement) => {
        await userEvent.selectOptions(await within(sheet).findByLabelText("Categoria"), "lazer");
        await userEvent.type(amountIn(sheet), "10");
        await save(sheet);
      },
      expected: { method: "post", path: "budgets", body: { category: "lazer", amount: 1_000, year: 2026, month: 12 } },
    },
    {
      name: "change",
      button: "Editar meta de Marketing",
      run: save,
      expected: {
        method: "put",
        path: "budgets/meta-marketing",
        body: { version: 3, amount: 100_000, year: 2026, month: 12 },
      },
    },
    {
      name: "remove",
      button: "Editar meta de Marketing",
      run: async (sheet: HTMLElement) => {
        await userEvent.click(within(sheet).getByRole("button", { name: "Remover meta" }));
        const dialog = await screen.findByRole("alertdialog");
        expect(dialog).toHaveTextContent("a partir de dezembro de 2026");
        await userEvent.click(within(dialog).getByRole("button", { name: "Remover meta" }));
      },
      expected: { method: "delete", path: "budgets/meta-marketing?version=3&year=2026&month=12", body: null },
    },
  ];
  const answerAll = () => {
    answer("post", "budgets", () => {});
    answer("put", "budgets/:id", () => {});
    answer("delete", "budgets/:id", () => {});
  };

  it.each(actions)("$name: keeps the month shown while another one loads", async ({ button, run, expected }) => {
    open();
    await screen.findByRole("button", { name: button });
    server.use(
      http.get(`${inBook}/budgets`, async () => {
        await delay("infinite");
        return HttpResponse.json({ data: month });
      }),
    );
    answerAll();
    goToNovember();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Mês" })).toHaveDisplayValue("Novembro"));
    await press(button);
    const sheet = await screen.findByRole("dialog");
    await waitFor(() => expect(sheet).toHaveTextContent("Vale a partir de dezembro de 2026"));
    await run(sheet);
    await waitFor(() => expect(sent).toEqual([expected]));
  });

  it.each(actions)("$name: keeps what was open when the month and the data change", async ({ button, run, expected }) => {
    open();
    await press(button);
    const sheet = await screen.findByRole("dialog");
    await waitFor(() => expect(sheet).toHaveTextContent("Vale a partir de dezembro de 2026"));
    const newer = use("marketing", "Marketing novo", { amount: 700_000, next_change_month: "2026-12" });
    newer.budget.version = 9;
    month = { ...month, budgets: [newer, use("lazer", "Lazer")] };
    answerAll();
    goToNovember();
    expect(await screen.findByRole("link", { name: /^Marketing novo/, hidden: true })).toBeInTheDocument();
    expect(sheet).toHaveTextContent("Vale a partir de dezembro de 2026, até você mudar.");
    expect(sheet).not.toHaveTextContent("Marketing novo");
    await run(sheet);
    await waitFor(() => expect(sent).toEqual([expected]));
  });
});

describe("reserve", () => {
  it("says what is saved, the goal, how far it goes and how it is counted", async () => {
    open();
    const card = await reserveCard();
    expect(card).toHaveTextContent("R$ 18.000,00 guardados");
    expect(card).toHaveTextContent("Meta: R$ 30.000,00, o equivalente a 6 meses de gastos.");
    expect(card).toHaveTextContent("Hoje cobre 3 meses e meio");
    expect(card).toHaveTextContent("Faltam R$ 12.000,00");
    expect(card).toHaveTextContent(
      "Conta os investimentos de baixo risco, menos os resgates, efetivados até hoje. Gasto médio usado: R$ 5.000,00 por mês, dos últimos 12 meses completos.",
    );
  });

  it("says when the goal is reached", async () => {
    reserve.target = { ...target, missing: 0 };
    open();
    const card = await reserveCard();
    expect(card).toHaveTextContent("Meta atingida");
    expect(card).not.toHaveTextContent("Faltam");
  });

  it.each([
    ["no_complete_month", "Ainda não dá para calcular a meta."],
    ["no_recent_expense", "não há gastos nos últimos 12 meses completos"],
  ] as const)("explains a goal that cannot be calculated: %s", async (missing_target, text) => {
    reserve = { months: 6, saved: 0, target: null, missing_target };
    open();
    const card = await reserveCard();
    expect(card).toHaveTextContent(text);
    expect(card).toHaveTextContent("R$ 0,00");
    expect(card).toHaveTextContent("Nada guardado em investimentos de baixo risco hoje. Lance um para ele contar na reserva.");
    expect(within(card).getByRole("link", { name: "Lance um" }).getAttribute("href")).toMatch(/^\/financeiro\/lancamentos\?livro=.+&novo=1$/);
    expect(card).not.toHaveTextContent("Gasto médio usado");
  });

  it("changes the months, from 1 to 60", async () => {
    open();
    await press("Editar meta da reserva");
    const sheet = await screen.findByRole("dialog", { name: "Editar meta da reserva" });
    const months = within(sheet).getByLabelText("Meses de gastos");
    expect(months).toHaveValue("6");
    for (const wrong of ["0", "61", "1,5"]) {
      await userEvent.clear(months);
      await userEvent.type(months, wrong);
      await save(sheet);
      expect(await within(sheet).findByText("Informe um número de 1 a 60.")).toBeInTheDocument();
    }
    await userEvent.clear(months);
    await userEvent.type(months, "12");
    answer("put", "reserve", () => {
      reserve = { ...reserve, months: 12, version: 1 };
    });
    await save(sheet);
    expect(await screen.findByText("Meta da reserva salva.")).toBeInTheDocument();
    expect(sent).toEqual([{ method: "put", path: "reserve", body: { months: 12, version: null } }]);
    expect(await reserveCard()).toHaveTextContent("o equivalente a 12 meses de gastos");
  });
});

it("fails one part at a time", async () => {
  open();
  server.use(http.get(`${inBook}/budgets`, () => refuse(403, "forbidden")));
  expect(await screen.findByText("Não foi possível carregar as metas.")).toBeInTheDocument();
  expect(await reserveCard()).toHaveTextContent("Faltam R$ 12.000,00");
  expect(screen.queryByRole("button", { name: "Definir meta" })).not.toBeInTheDocument();
});

it("writes the texts of months and percentages", () => {
  expect(["0.0", "0.5", "1.0", "1.5", "3.0"].map(coveredText)).toEqual([
    "Hoje cobre menos de meio mês",
    "Hoje cobre meio mês",
    "Hoje cobre 1 mês",
    "Hoje cobre 1 mês e meio",
    "Hoje cobre 3 meses",
  ]);
  expect([1, 5, 12].map((complete_months) => averageMonthsText({ ...target, complete_months }))).toEqual([
    "do único mês completo deste livro",
    "dos 5 meses completos deste livro",
    "dos últimos 12 meses completos",
  ]);
  expect(percentageText("1234.5")).toBe("1.234,5%");
  expect(validityText({ year: 2026, month: 12 }, null)).toContain("até você mudar");
});
