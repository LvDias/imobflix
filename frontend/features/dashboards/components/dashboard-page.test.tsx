import { onlineManager, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import type { Asked, Numbers } from "../api/use-dashboard";
import { DashboardPage } from "./dashboard-page";
import { DashboardsWatch } from "./dashboards-watch";

const month = { from: "2026-12-01", to: "2026-12-31" };
const year = { from: "2026-01-01", to: "2026-12-31" };
const ok = { state: "ok", is_whole: true, covers_everything: true } as const;
const money = (id: string, label: string, total: number | null, previous_total: number | null = null): Numbers => ({
  ...ok, id, unit: "cents", ...month, columns: [{ label, total, previous_total }],
});
const monthNames = ["Janeiro", "Fevereiro", "Março"];
const monthly = (values: number[][]) => values.map((each, index) => ({ key: `2026-0${index + 1}`, label: monthNames[index], values: each }));
const part = (label: string, value: number) => ({ key: label, label, values: [value] });

let answers: Numbers[];
let permissions: string[];
let role: string;
let books: { id: string; name: string }[];
let asked: Asked[][];
let status: number;
let answered: Promise<void> | undefined;

beforeEach(() => {
  permissions = ["finance:access", "customer:read"];
  books = [{ id: "empresa", name: "Empresa Exemplo" }];
  asked = [];
  role = "owner";
  status = 200;
  answered = undefined;
  answers = [
    money("income", "Receitas", 1_000_000, 320_000),
    money("expense", "Gastos", 575_000),
    money("result", "Resultado", 425_000),
    { ...ok, id: "months", unit: "cents", ...year, group_label: "Mês", columns: [{ label: "Receitas", total: 500 }, { label: "Gastos", total: 200 }], rows: monthly([[100_00, 0], [400_00, 200_00], [0, 0]]) },
    { ...ok, id: "categories", unit: "cents", ...month, group_label: "Categoria", columns: [{ label: "Gastos", total: 1_000 }], rows: [part("Equipe", 250), part("Marketing", 600), part("A", 50), part("B", 40), part("C", 30), part("D", 20), part("E", 10)] },
    { ...ok, id: "stages", unit: "count", group_label: "Etapa", columns: [{ label: "Quantidade", total: 9 }], rows: [part("Novo", 6), part("Visita", 3)] },
    { ...ok, id: "closed", unit: "count", ...year, group_label: "Mês", columns: [{ label: "Quantidade", total: 0 }], rows: monthly([[0], [0], [0]]) },
  ];
});

function open(address = "") {
  server.use(
    http.get("*/api/me", () => HttpResponse.json({ data: { id: "ana", name: "Ana Exemplo", workspace: { id: "conta", role, permissions } } })),
    http.get("*/api/finance/books", () => HttpResponse.json({ data: books })),
    http.post("*/api/dashboard-numbers", async ({ request }) => {
      const { cards } = (await request.json()) as { cards: Asked[] };
      asked.push(cards);
      await answered;
      if (status !== 200) return HttpResponse.json({ error: { code: "refused", message: "Não" } }, { status });
      return HttpResponse.json({ data: answers.filter(({ id }) => cards.some((card) => card.id === id)) });
    }),
  );
  const client = createQueryClient();
  render(
    <NuqsTestingAdapter hasMemory searchParams={address}>
      <QueryClientProvider client={client}>
        <DashboardsWatch />
        <DashboardPage />
      </QueryClientProvider>
    </NuqsTestingAdapter>,
  );
  return client;
}

const card = (name: string) => screen.findByRole("region", { name });
const replace = (id: string, change: Partial<Numbers>) => {
  answers = answers.map((each) => (each.id === id ? { ...each, ...change } : each));
};

afterEach(() => onlineManager.setOnline(true));

describe("the ready panel", () => {
  it("shows the eight cards from one reading, with their numbers written", async () => {
    open();
    await waitFor(async () => expect(await card("Receitas")).toHaveTextContent("dezembro de 2026R$ 10.000,00Em novembro: R$ 3.200,00"));
    expect(await card("Gastos")).toHaveTextContent(/R\$ 5\.750,00$/);
    expect(await card("Quanto sobra de cada receita")).toHaveTextContent(/42,5%$/);
    expect(screen.getAllByRole("region").map((each) => within(each).getByRole("heading").textContent)).toHaveLength(8);
    expect(asked).toHaveLength(1);
    expect(asked[0][0]).toMatchObject({ measures: ["income"], filter: { book_id: "empresa", with_pending: false } });

    const categories = within(await card("Gastos por categoria")).getAllByRole("listitem").map((item) => item.textContent);
    expect(categories.slice(0, 2)).toEqual(["MarketingR$ 6,00 (60,0%)", "EquipeR$ 2,50 (25,0%)"]);
    expect(categories.at(-1)).toBe("DemaisR$ 0,30 (3,0%)");
    expect(within(await card("Negócios abertos por etapa")).getAllByRole("listitem").map((item) => item.textContent)).toEqual(["Novo6", "Visita3"]);
    expect(await card("Negócios fechados por mês")).toHaveTextContent("Nenhum negócio fechado em 2026.");
  });

  it("gives the numbers of a chart in a table", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Ver em tabela: Receitas e gastos por mês" }));
    const table = screen.getByRole("table", { name: "Receitas e gastos por mês" });
    expect(within(table).getByRole("row", { name: /Fevereiro/ })).toHaveTextContent("FevereiroR$ 400,00R$ 200,00");
  });

  it("tells a card without access from one that failed, and neither gives a number to a formula", async () => {
    replace("income", { state: "no_access", columns: [] });
    open();
    const denied = "Você não tem mais acesso a estes dados.";
    await waitFor(async () => expect(await card("Receitas")).toHaveTextContent(denied));
    expect(await card("Quanto sobra de cada receita")).toHaveTextContent(denied);
    expect(await card("Gastos")).toHaveTextContent("R$ 5.750,00");

    replace("income", { state: "failed" });
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    await waitFor(async () => expect(await card("Receitas")).toHaveTextContent("Não foi possível ler estes dados."));
    expect(await card("Quanto sobra de cada receita")).toHaveTextContent('"Receitas" não carregou.');
  });

  it("never reads a month without a value as zero", async () => {
    replace("income", { columns: [{ label: "Receitas", total: null }] });
    open();
    await waitFor(async () => expect(await card("Receitas")).toHaveTextContent("Ainda sem valor"));
    expect(await card("Quanto sobra de cada receita")).toHaveTextContent('"Receitas" ainda não tem valor.');
  });

  it("keeps no older number when the whole reading is refused", async () => {
    open();
    await screen.findByText("R$ 10.000,00");
    status = 429;
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Espere um minuto e tente de novo.");
    expect(screen.queryByText("R$ 10.000,00")).not.toBeInTheDocument();
    status = 200;
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findByText("R$ 10.000,00")).toBeInTheDocument();
  });

  it("lets go of the numbers and reads them again when only the role changes", async () => {
    const client = open();
    await screen.findByText("R$ 10.000,00");
    role = "broker";
    let answer = () => {};
    answered = new Promise((resolve) => (answer = resolve));
    replace("income", { columns: [{ label: "Receitas", total: 700_000 }] });
    await act(() => client.refetchQueries({ queryKey: currentUserKey }));
    // Before the new answer comes.
    await waitFor(() => expect(screen.queryByText("R$ 10.000,00")).not.toBeInTheDocument());
    answer();
    expect(await screen.findByText("R$ 7.000,00")).toBeInTheDocument();
    expect(asked).toHaveLength(2);
  });

  it("without network, says that it failed and takes the numbers away", async () => {
    open();
    await screen.findByText("R$ 10.000,00");
    onlineManager.setOnline(false);
    server.use(http.post("*/api/dashboard-numbers", () => HttpResponse.error()));
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    expect(await screen.findByRole("alert", undefined, { timeout: 5_000 })).toHaveTextContent("Não foi possível ler os números do painel.");
    expect(screen.queryByText("R$ 10.000,00")).not.toBeInTheDocument();
  });

  it.each([
    [["customer:read"], ["Negócios abertos por etapa", "Negócios fechados por mês"]],
    [["finance:access"], ["Receitas", "Gastos", "Resultado", "Quanto sobra de cada receita", "Receitas e gastos por mês", "Gastos por categoria"]],
  ])("with %s it has only the cards of what the person opens", async (allowed, titles) => {
    permissions = allowed;
    open();
    await waitFor(() => expect(asked).toHaveLength(1));
    expect(screen.getAllByRole("heading", { level: 2 }).map((title) => title.textContent)).toEqual(titles);
    expect(asked[0].some(({ source }) => source === "finance_results")).toBe(allowed.includes("finance:access"));
  });

  it("asks nothing for who opens neither area", async () => {
    permissions = ["property:read"];
    open();
    expect(await screen.findByText("Nada para mostrar no painel.")).toBeInTheDocument();
    expect(asked).toEqual([]);
  });

  it("without a book says where the numbers of Financeiro come from", async () => {
    books = [];
    open();
    expect(await screen.findByRole("link", { name: "Abrir Financeiro" })).toHaveAttribute("href", "/financeiro");
    expect(screen.getAllByRole("heading", { level: 2 })).toHaveLength(2);
  });

  it("reads the chosen book, and the first one when the address names a book that is not there", async () => {
    books.push({ id: "pessoal", name: "Pessoal" });
    open("?livro=alheio");
    const picker = await screen.findByRole("combobox", { name: "Livro" });
    expect(picker).toHaveValue("empresa");
    await userEvent.selectOptions(picker, "Pessoal");
    await waitFor(() => expect(asked.at(-1)?.[0].filter?.book_id).toBe("pessoal"));
  });
});
