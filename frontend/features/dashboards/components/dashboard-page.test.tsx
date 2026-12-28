import { onlineManager, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { useQueryState } from "nuqs";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { businessDate } from "@/components/shared/business-date";
import { createQueryClient } from "@/components/shared/providers";
import { downloadCsv } from "@/lib/formula/csv";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import type { Asked, Numbers } from "../api/use-dashboard";
import type { Panel } from "../api/use-saved-panel";
import { monthsUntil, type Card } from "../catalog";
import { DashboardPage } from "./dashboard-page";
import { DashboardsWatch } from "./dashboards-watch";

vi.mock("@/lib/formula/csv", async (load) => ({ ...(await load<typeof import("@/lib/formula/csv")>()), downloadCsv: vi.fn() }));
// One test opens the page for another person, which the real one refuses in the same document.
vi.mock("@/lib/api/send", async (load) => ({ ...(await load<typeof import("@/lib/api/send")>()), confirmPerson: vi.fn() }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn() }) }));

const month = { from: "2026-12-01", to: "2026-12-31" };
const year = { from: "2026-01-01", to: "2026-12-31" };
const ok = { state: "ok", from: null, to: null, group_label: null, rows: null, is_whole: true, covers_everything: true, undated: null, counted: null, credit_card: null } as const;
const column = (label: string, total: number | null, previous_total: number | null = null) => ({ label, total, previous_total });
const money = (id: string, label: string, total: number | null, previous_total: number | null = null): Numbers => ({
  ...ok, id, unit: "cents", ...month, columns: [column(label, total, previous_total)],
});
const monthNames = ["Janeiro", "Fevereiro", "Março"];
const monthly = (values: number[][]) => values.map((each, index) => ({ key: `2026-0${index + 1}`, label: `${monthNames[index]} de 2026`, values: each }));
const part = (label: string, value: number) => ({ key: label, label, values: [value] });

let answers: Numbers[];
let permissions: string[];
let role: string;
let me: { id: string; account: string; properties_enabled: boolean };
let books: { id: string; name: string }[];
let asked: Asked[][];
let panels: Panel[];
let saved: { method: string; id?: string; body: { version?: number; name: string; cards: Card[] } }[];
// The answer of a saving, when it is not the panel.
let refusal: (() => Response | Promise<Response>) | undefined;
let removal: () => Response;
// Holds the reading of the panels.
let reread: Promise<void> | undefined;
let status: number;
let answered: Promise<void> | undefined;
type CreditCard = NonNullable<Numbers["credit_card"]>;
// By book. Undefined: the list fails.
let categories: { id: string; name: string; group: string; version: number }[];
let creditCards: Record<string, { id: string; name: string; invoice: { due_on: string } }[] | undefined>;
const invoice: CreditCard["invoice"] = { closing_on: "2027-01-05", due_on: "2027-01-12", status: "open", total: 134_000, pending: 134_000, pending_count: 3, settled: 0 };
const ofCredit = (id: string, change: Partial<CreditCard> = {}, value = 134_000): Numbers => ({
  ...ok, id, unit: "cents", columns: [column("Fatura", value)], credit_card: { name: "Cartão Azul", limit: 800_000, available: 480_000, invoice, ...change },
});

beforeEach(() => {
  // Without a mouse.
  vi.spyOn(window, "matchMedia").mockImplementation(() => Object.assign(new EventTarget(), { matches: false }) as unknown as MediaQueryList);
  permissions = ["finance:access", "customer:read"];
  books = [{ id: "empresa", name: "Empresa Exemplo" }];
  asked = [];
  panels = [];
  saved = [];
  refusal = undefined;
  reread = undefined;
  removal = () => new HttpResponse(null, { status: 204 });
  role = "owner";
  me = { id: "ana", account: "conta", properties_enabled: false };
  status = 200;
  answered = undefined;
  creditCards = { empresa: [], pessoal: [] };
  categories = [
    { id: "marketing", name: "Marketing", group: "expense", version: 1 },
    { id: "vendas", name: "Vendas", group: "income", version: 1 },
  ];
  answers = [
    money("income", "Receitas", 1_000_000, 320_000),
    money("expense", "Gastos", 575_000),
    money("result", "Resultado", 425_000),
    { ...ok, id: "months", unit: "cents", ...year, group_label: "Mês", columns: [column("Receitas", 500), column("Gastos", 200)], rows: monthly([[100_00, 0], [400_00, 200_00], [0, 0]]) },
    { ...ok, id: "categories", unit: "cents", ...month, group_label: "Categoria", columns: [column("Gastos", 1_000)], rows: [part("Equipe", 250), part("Marketing", 600), part("A", 50), part("B", 40), part("C", 30), part("D", 20), part("E", 10)] },
    { ...ok, id: "stages", unit: "count", group_label: "Etapa", columns: [column("Quantidade", 9)], rows: [part("Novo", 6), part("Visita", 3)] },
    { ...ok, id: "closed", unit: "count", ...year, group_label: "Mês", columns: [column("Quantidade", 0)], rows: monthly([[0], [0], [0]]) },
  ];
});

const panelOf = (cards: Card[], version = 1, change: Partial<Panel> = {}): Panel => ({
  id: "painel", name: "Painel", cards, version, created_at: "2026-12-25T12:00:00Z", updated_at: "2026-12-25T12:00:00Z", ...change,
});
const gone = () => HttpResponse.json({ error: { code: "not_found", message: "Não encontrado" } }, { status: 404 });
async function save(method: string, request: Request, id?: string) {
  const body = (await request.json()) as (typeof saved)[number]["body"];
  saved.push({ method, id, body });
  if (refusal) return refusal();
  if (id && !panels.some((each) => each.id === id)) return gone();
  const panel = panelOf(body.cards, (body.version ?? 0) + 1, { id: id ?? (panels.length ? `painel-${panels.length + 1}` : "painel"), name: body.name });
  panels = id ? panels.map((each) => (each.id === id ? panel : each)) : [...panels, panel];
  return HttpResponse.json({ data: panel }, { status: method === "POST" ? 201 : 200 });
}

// As "Voltar" of the browser: the address changes, and the page did not ask for it.
function OtherAddress() {
  const [, setAddress] = useQueryState("painel");
  return <button onClick={() => void setAddress("a")}>Voltar do navegador</button>;
}

function open(address = "") {
  server.use(
    http.get("*/api/me", () => HttpResponse.json({ data: { id: me.id, name: "Ana Exemplo", properties_enabled: me.properties_enabled, workspace: { id: me.account, role, permissions } } })),
    http.get("*/api/finance/books", () => HttpResponse.json({ data: books })),
    http.get("*/api/finance/books/:book/cards", ({ params }) => {
      const data = creditCards[String(params.book)];
      return data ? HttpResponse.json({ data }) : HttpResponse.json({ error: { code: "internal", message: "Falhou" } }, { status: 500 });
    }),
    http.get("*/api/finance/books/:book/catalog", () => HttpResponse.json({ data: { accounts: [], cards: [], ids_with_entries: [], subcategories: [], categories } })),
    http.get("*/api/stages", () => HttpResponse.json({ data: [{ id: "visita", name: "Visita", kind: "open" }, { id: "fechado", name: "Fechado", kind: "closed" }] })),
    http.get("*/api/dashboards", async () => {
      await reread;
      return HttpResponse.json({ data: panels });
    }),
    http.post("*/api/dashboards", ({ request }) => save("POST", request)),
    http.put("*/api/dashboards/:id", ({ request, params }) => save("PUT", request, String(params.id))),
    http.delete("*/api/dashboards/:id", ({ params }) => {
      panels = panels.filter(({ id }) => id !== params.id);
      return removal();
    }),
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
        <OtherAddress />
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
    await waitFor(async () => expect(await card("Receitas")).toHaveTextContent("dezembro de 2026 · efetivadoR$ 10.000,00Em novembro: R$ 3.200,00"));
    expect(await card("Gastos")).toHaveTextContent(/R\$ 5\.750,00$/);
    expect(await card("Quanto sobra de cada receita")).toHaveTextContent(/42,5%$/);
    expect(screen.getAllByRole("region").map((each) => within(each).getByRole("heading").textContent)).toHaveLength(8);
    expect(asked).toHaveLength(1);
    expect(asked[0][0]).toMatchObject({ measures: ["income"], filter: { book_id: "empresa" } });

    const categories = within(await card("Gastos por categoria")).getAllByRole("listitem").map((item) => item.textContent);
    expect(categories.slice(0, 2)).toEqual(["MarketingR$ 6,00 (60,0%)", "EquipeR$ 2,50 (25,0%)"]);
    expect(categories.at(-1)).toBe("DemaisR$ 0,30 (3,0%)");
    expect(within(await card("Negócios abertos por etapa")).getAllByRole("listitem").map((item) => item.textContent)).toEqual(["Novo6", "Visita3"]);
    expect(await card("Negócios fechados por mês")).toHaveTextContent("Nenhum negócio fechado em 2026.");
  });

  describe("without any number yet", () => {
    const blank = "Ainda não há números para mostrar.";
    beforeEach(() => {
      permissions = ["finance:access", "customer:read", "customer:write"];
      answers = answers.map((each) => ({
        ...each,
        columns: each.columns.map(({ label }) => column(label, 0, each.id === "income" ? 0 : null)),
        rows: each.rows && (each.id === "categories" ? [] : each.rows.map((row) => ({ ...row, values: row.values.map(() => 0) }))),
      }));
    });

    it("says what fills it and where to begin, in place of the cards", async () => {
      open();
      expect(await screen.findByText(blank)).toBeInTheDocument();
      expect(screen.getByText("O painel se preenche sozinho com os seus lançamentos e negócios. Do Financeiro, só conta o que já foi efetivado.")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "Novo negócio" })).toHaveAttribute("href", "/negocios?novo=1");
      expect(screen.getByRole("link", { name: "Novo lançamento" })).toHaveAttribute("href", "/financeiro/lancamentos?livro=empresa&novo=1");
      expect(screen.queryByRole("region")).not.toBeInTheDocument();

      replace("stages", { columns: [column("Quantidade", 1)], rows: [part("Novo", 1)] });
      await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
      expect(await card("Receitas")).toHaveTextContent("R$ 0,00");
      expect(screen.queryByText(blank)).not.toBeInTheDocument();
    });

    it("says that it is only of this book when there is another one", async () => {
      books.push({ id: "pessoal", name: "Pessoal" });
      open();
      expect(await screen.findByText("Ainda não há números para mostrar neste livro.")).toBeInTheDocument();
      expect(screen.getByRole("combobox", { name: "Livro" })).toBeInTheDocument();
    });

    it("leads to Financeiro without a book, and offers nothing that the person may not do", async () => {
      books = [];
      permissions = ["finance:access", "customer:read"];
      open();
      expect(await screen.findByText(blank)).toBeInTheDocument();
      expect(screen.getAllByRole("link").map((link) => link.textContent)).toEqual(["Abrir Financeiro"]);
      expect(screen.queryByText(/quando você tiver um livro/)).not.toBeInTheDocument();
    });

    it("says nothing of money to who does not open Financeiro", async () => {
      permissions = ["customer:read", "customer:write"];
      open();
      expect(await screen.findByText("O painel se preenche sozinho com os seus negócios.")).toBeInTheDocument();
      expect(screen.getAllByRole("link").map((link) => link.textContent)).toEqual(["Novo negócio"]);
    });

    it.each<[string, () => void]>([
      ["the month before had one", () => replace("income", { columns: [column("Receitas", 0, 320_000)] })],
      ["one card failed", () => replace("closed", { state: "failed", columns: [], rows: null })],
      ["one has no access", () => replace("income", { state: "no_access", columns: [] })],
      ["one has no value yet", () => replace("income", { columns: [column("Receitas", null)] })],
      ["the person arranged the panel", () => (panels = [panelOf([{ id: "income", kind: "numbers", title: "Receitas", width: 3, height: 4, chart: "number", source: "finance_results", measures: ["income"], period: "this_month", filter: { book_id: "empresa" } }])])],
    ])("keeps the cards when %s", async (_, change) => {
      change();
      open();
      expect(await card("Receitas")).toBeInTheDocument();
      await waitFor(() => expect(document.querySelector("[aria-busy=true]")).toBeNull());
      expect(screen.queryByText(blank)).not.toBeInTheDocument();
    });
  });

  it("on a phone gives one number only the height of its text, but never in a panel that the person arranged", async () => {
    const steps = async (name: string) => (await card(name)).style.getPropertyValue("--phone-steps");
    open();
    expect(await steps("Receitas")).toBe("2");
    expect(await steps("Quanto sobra de cada receita")).toBe("2");
    expect(await steps("Gastos por categoria")).toBe("8");
    await userEvent.click(screen.getByRole("button", { name: "Editar painel" }));
    expect(await steps("Receitas")).toBe("4");
    await userEvent.click(screen.getByRole("button", { name: "Tirar Negócios fechados por mês" }));
    await userEvent.click(screen.getByRole("button", { name: "Pronto" }));
    await screen.findByRole("button", { name: "Editar painel" });
    expect(await steps("Receitas")).toBe("4");
  });

  it("writes smaller an amount from a million on, only in a narrow card", async () => {
    replace("income", { columns: [column("Receitas", 1_250_000_000)] });
    open();
    expect((await screen.findByText("R$ 12.500.000,00")).closest("p")).toHaveClass("xl:text-lg");
    expect(screen.getByText("R$ 5.750,00").closest("p")).not.toHaveClass("xl:text-lg");
  });

  it("gives the numbers of a chart in a table", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Ver em tabela: Receitas e gastos por mês" }));
    const table = screen.getByRole("table", { name: "Receitas e gastos por mês" });
    expect(within(table).getByRole("row", { name: /Fevereiro/ })).toHaveTextContent("Fevereiro de 2026R$ 400,00R$ 200,00");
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
    replace("income", { columns: [column("Receitas", null)] });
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
    replace("income", { columns: [column("Receitas", 700_000)] });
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

const titles = () => screen.getAllByRole("region").map((each) => within(each).getByRole("heading").textContent);
const press = (name: string | RegExp) => userEvent.click(screen.getByRole("button", { name }));
async function edit() {
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Editar painel" }));
  expect(screen.getByRole("heading", { name: "Editar painel" })).toHaveFocus();
}

describe("the editing", () => {
  it("saves what was moved, adjusted and put, and only then reads it", async () => {
    await edit();
    // The formula is written and not calculated, so that a heavy one can always be changed.
    expect(await card("Quanto sobra de cada receita")).toHaveTextContent("=SE([Receitas]=0; 0; [Resultado]/[Receitas])");
    await press("Mover Gastos para antes");
    expect(titles().slice(0, 2)).toEqual(["Gastos", "Receitas"]);
    expect(screen.getByRole("button", { name: "Mover Gastos para antes" })).toHaveFocus();
    expect(screen.getByRole("button", { name: "Mover Gastos para antes" })).toHaveAttribute("aria-disabled", "true");

    await press("Ajustar Resultado");
    const sheet = within(screen.getByRole("dialog", { name: "Ajustar cartão" }));
    await userEvent.clear(sheet.getByLabelText("Título"));
    await userEvent.type(sheet.getByLabelText("Título"), "  Meu   resultado ");
    await userEvent.click(sheet.getByRole("radio", { name: "Colunas por mês" }));
    await userEvent.selectOptions(sheet.getByLabelText("Período"), "Últimos 12 meses");
    await userEvent.click(sheet.getByRole("button", { name: "Aplicar" }));
    expect(await card("Meu resultado")).toHaveTextContent("O número aparece quando você tocar em Pronto.");
    expect(await card("Quanto sobra de cada receita")).toHaveTextContent("[Meu resultado]/[Receitas]");

    await press("Pôr cartão");
    await userEvent.click(within(screen.getByRole("dialog", { name: "Pôr cartão" })).getByRole("button", { name: "Pôr: Perdidos por motivo" }));
    await waitFor(async () => expect(await card("Perdidos por motivo")).toHaveFocus());
    expect(asked).toHaveLength(1);

    await press("Pronto");
    expect(await screen.findByRole("button", { name: "Editar painel" })).toBeInTheDocument();
    expect(saved).toHaveLength(1);
    const { method, body } = saved[0];
    expect(method).toBe("POST");
    expect(body.cards.map(({ id }) => id)).toEqual(["expense", "income", "result", "margin", "months", "categories", "stages", "closed", "c9"]);
    expect(body.cards[2]).toEqual({
      id: "result", kind: "numbers", title: "Meu resultado", width: 6, height: 8, chart: "bar", source: "finance_results",
      measures: ["result"], group_by: "month", period: "last_12_months", filter: { book_id: "empresa" },
    });
    expect(body.cards[8]).toEqual({ id: "c9", kind: "numbers", title: "Perdidos por motivo", width: 6, height: 8, chart: "bar", source: "lost_deals", measures: ["count"], group_by: "reason" });
    await waitFor(() => expect(asked).toHaveLength(2));
  });

  it("brings a new card with the mouse: Escape gives it up, and nothing is sent before it is put", async () => {
    vi.mocked(window.matchMedia).mockImplementation((query) => Object.assign(new EventTarget(), { matches: query.includes("hover") }) as unknown as MediaQueryList);
    await edit();
    const take = async () => {
      await press("Pôr cartão");
      await press("Pôr: Perdidos por motivo");
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    };
    await take();
    expect(titles()).toHaveLength(9);
    await userEvent.keyboard("{Escape}");
    expect(titles()).toHaveLength(8);
    expect(screen.getByRole("heading", { name: "Editar painel" })).toHaveFocus();
    await take();
    await press("Pronto");
    expect(await screen.findByRole("button", { name: "Editar painel" })).toBeInTheDocument();
    expect(saved[0].body.cards.map(({ title }) => title)).toContain("Perdidos por motivo");
  });

  it.each([
    ["the mouse", true, /^Pôr: Clientes novos$/, "Clientes novos"],
    ["a finger", false, /^Pôr: Clientes novos$/, "Clientes novos"],
    ["a formula", false, "Pôr no painel", "Minha conta"],
  ])("brings one card, and not two, to who presses twice while the sheet closes: %s", async (_, matches, button, name) => {
    vi.mocked(window.matchMedia).mockImplementation(() => Object.assign(new EventTarget(), { matches }) as unknown as MediaQueryList);
    // The sheet stays on the page while it leaves, as in the browser.
    const leaving = document.head.appendChild(document.createElement("style"));
    leaving.textContent = '[role=dialog][data-state="closed"] { animation-name: leave; }';
    try {
      await edit();
      await press("Pôr cartão");
      if (name === "Minha conta") {
        await press(/^Criar com fórmula/);
        await userEvent.type(screen.getByRole("combobox", { name: "Fórmula" }), "1");
      }
      const put = screen.getByRole("button", { name: button });
      await userEvent.click(put);
      expect(put).toBeInTheDocument();
      await userEvent.click(put);
      expect(document.querySelectorAll("[data-place]")).toHaveLength(0);
      expect([...document.querySelectorAll("[data-card] h2")].filter((title) => title.textContent === name)).toHaveLength(1);
    } finally {
      leaving.remove();
    }
  });

  it("shows in the list how each card is drawn", async () => {
    await edit();
    await press("Pôr cartão");
    const drawingOf = (name: string) => screen.getByRole("button", { name: `Pôr: ${name}` }).closest("li")?.querySelector("svg")?.innerHTML;
    const drawings = ["Receitas", "Receitas e gastos por mês", "Gastos por categoria", "Perdidos por motivo"].map(drawingOf);
    expect(drawings.every(Boolean)).toBe(true);
    expect(new Set(drawings).size).toBe(4);
    expect(drawingOf("Perdidos por mês")).toBe(drawingOf("Receitas e gastos por mês"));
  });

  it("is dragged from its row in the list, and not from the button, which has its click", async () => {
    vi.mocked(window.matchMedia).mockImplementation((query) => Object.assign(new EventTarget(), { matches: query.includes("hover") }) as unknown as MediaQueryList);
    await edit();
    await press("Pôr cartão");
    const slip = (from: Element) => {
      fireEvent.pointerDown(from, { button: 0, clientX: 10, clientY: 10 });
      fireEvent.pointerMove(from, { buttons: 1, clientX: 30, clientY: 10 });
    };
    slip(screen.getByRole("button", { name: "Pôr: Perdidos por motivo" }));
    expect(screen.getByRole("dialog", { name: "Pôr cartão" })).toBeInTheDocument();
    slip(screen.getByText("Perdidos por motivo"));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(titles()).toHaveLength(9);
    expect(titles()).toContain("Perdidos por motivo");
    await userEvent.keyboard("{Escape}");
  });

  it("keeps the height that the finger gave, also when no frame runs between the last move and the end", async () => {
    await edit();
    const edge = (await card("Receitas")).querySelector('[data-edge="s"]') as Element;
    const finger = { pointerId: 5, pointerType: "touch", isPrimary: true, button: 0, clientX: 100 };
    fireEvent.pointerDown(edge, { ...finger, clientY: 400 });
    fireEvent.pointerMove(window, { ...finger, clientY: 460 });
    await waitFor(() => expect(document.querySelector("[data-place]")).toBeInTheDocument());
    fireEvent.pointerMove(window, { ...finger, clientY: 600 });
    fireEvent.pointerUp(window, { ...finger, clientY: 600 });
    expect((await card("Receitas")).style.getPropertyValue("--steps")).toBe("5");
    expect(screen.getByText(/^Receitas: posição 1 de 8, largura 3 de 12, altura/)).toBeInTheDocument();
  });

  it("takes out with a card the formulas that calculate with it, after asking", async () => {
    await edit();
    await press("Tirar Gastos");
    expect(await card("Resultado")).toHaveFocus();
    await press("Tirar Receitas");
    expect(screen.getByRole("alertdialog")).toHaveTextContent("“Quanto sobra de cada receita” faz a conta com este cartão e sai junto.");
    await press("Tirar todos");
    expect(titles()).toEqual(["Resultado", "Receitas e gastos por mês", "Gastos por categoria", "Negócios abertos por etapa", "Negócios fechados por mês"]);
  });

  it("gives back the panel as it was, after asking, and asks nothing when nothing changed", async () => {
    await edit();
    await press("Cancelar");
    await press("Editar painel");
    await press("Tirar Gastos");
    await press("Cancelar");
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Descartar" }));
    expect(titles()).toHaveLength(8);
    expect(saved).toEqual([]);
  });

  it("does not write over a panel that changed in another place", async () => {
    panels = [panelOf([{ id: "income", kind: "numbers", title: "Receitas", width: 1, height: 1, chart: "number", source: "finance_results", measures: ["income"], period: "this_month", filter: { book_id: "empresa" } }], 3)];
    refusal = () => HttpResponse.json({ error: { code: "conflict", message: "Mudou" } }, { status: 409 });
    await edit();
    await press("Tirar Receitas");
    await press("Pronto");
    expect(await screen.findByRole("alert")).toHaveTextContent("Nada foi salvo: este painel mudou em outro lugar.");
    expect(saved[0].body.version).toBe(3);
    panels = [panelOf([{ ...panels[0].cards[0], title: "Do outro aparelho" }], 4)];
    await press("Recarregar");
    expect(await card("Do outro aparelho")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Editar painel" })).not.toBeInTheDocument();
  });

  it("makes the panel again, beside the ones that there are, when it was erased in another place", async () => {
    const mine: Card = { id: "income", kind: "numbers", title: "Receitas", width: 1, height: 1, chart: "number", source: "finance_results", measures: ["income"], period: "this_month", filter: { book_id: "empresa" } };
    panels = [panelOf([mine, { ...mine, id: "expense", title: "Gastos", measures: ["expense"] }], 3, { name: "Vendas" })];
    await edit();
    await press("Tirar Gastos");
    const other = panelOf([], 1, { id: "outro", name: "Do outro aparelho" });
    panels = [other];
    await press("Pronto");
    expect(await screen.findByRole("button", { name: "Editar painel" })).toBeInTheDocument();
    expect(saved.map(({ method }) => method)).toEqual(["PUT", "POST"]);
    expect(saved[1].body).toEqual({ name: "Vendas", cards: [mine] });
    expect(panels).toHaveLength(2);
    expect(titles()).toEqual(["Receitas"]);
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Vendas");
  });

  it.each([false, true])("made again, leaves nothing of the erased one behind it, with the answer lost: %s", async (isLost) => {
    panels = [panelOf([], 1, { id: "apagado" })];
    await edit();
    server.use(http.put("*/api/dashboards/apagado", gone));
    await press("Pôr cartão");
    await press("Pôr: Clientes novos");
    panels = [];
    if (isLost) {
      refusal = () => {
        refusal = undefined;
        panels = [panelOf(saved[0].body.cards)];
        return HttpResponse.error();
      };
      await press("Pronto");
      expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar se o painel foi salvo.");
    }
    await press("Pronto");
    await userEvent.click(await screen.findByRole("button", { name: "Opções do painel" }));
    expect(saved.map(({ method }) => method)).toEqual(["POST"]);
    await press("Excluir painel");
    await press("Excluir");
    expect(await card("Receitas")).toBeInTheDocument();
    expect(titles()).toHaveLength(8);
  });

  it("sent again after a lost answer, makes no second panel", async () => {
    await edit();
    await press("Tirar Gastos");
    refusal = () => {
      panels = [panelOf(saved[0].body.cards)];
      return HttpResponse.error();
    };
    await press("Pronto");
    expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar se o painel foi salvo.");
    await press("Pronto");
    expect(await screen.findByRole("button", { name: "Editar painel" })).toBeInTheDocument();
    expect(saved).toHaveLength(1);
    expect(titles()).toHaveLength(7);
  });

  it("keeps both when another device made the first one meanwhile", async () => {
    await edit();
    await press("Tirar Gastos");
    panels = [panelOf([], 1, { name: "Do outro aparelho" })];
    await press("Pronto");
    expect(await screen.findByRole("button", { name: "Editar painel" })).toBeInTheDocument();
    expect(panels.map(({ name }) => name)).toEqual(["Do outro aparelho", "Painel"]);
    expect(titles()).toHaveLength(7);
  });

  it("offers only the cards of what the person opens, and says of which book each one is", async () => {
    permissions = ["finance:access"];
    books.push({ id: "pessoal", name: "Pessoal" });
    await edit();
    expect(await card("Receitas")).toHaveTextContent("Empresa Exemplo");
    await press("Pôr cartão");
    expect(within(screen.getByRole("dialog", { name: "Pôr cartão" })).getAllByRole("region").map((area) => area.getAttribute("aria-label"))).toEqual(["Financeiro", "Cartão de crédito"]);
  });

  it("shows a card of a newer version only to be taken out", async () => {
    panels = [panelOf([{ id: "x", kind: "unknown", width: 1, height: 1 }])];
    await edit();
    expect(await card("Cartão de uma versão mais nova")).toHaveTextContent("Tire-o para salvar o painel.");
    expect(screen.queryByRole("button", { name: /^Ajustar/ })).not.toBeInTheDocument();
    expect(asked).toEqual([]);
  });

  it.each([
    ["Receitas e gastos por mês", ["Colunas", "Linhas", "Área", "Tabela"]],
    ["Gastos por categoria", ["Barras", "Rosca", "Tabela"]],
    ["Receitas", ["Número", "Colunas por mês", "Linhas por mês", "Área por mês", "Tabela por mês"]],
  ])("%s may be shown as %s", async (title, names) => {
    await edit();
    await press(`Ajustar ${title}`);
    expect(screen.getAllByRole("radio").map((option) => option.getAttribute("value"))).toHaveLength(names.length);
    const drawings = names.map((name) => screen.getByRole("radio", { name }).parentElement?.querySelector("svg")?.innerHTML);
    expect(drawings.every(Boolean)).toBe(true);
    expect(new Set(drawings).size).toBe(names.length);
  });

  it("draws a card already read in another way at once, and a table has nothing else to open", async () => {
    await edit();
    await press("Ajustar Gastos por categoria");
    expect(screen.getByRole("radio", { name: "Rosca" })).toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: "Tabela" }));
    expect(screen.getByRole("radio", { name: "Tabela" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Rosca" })).not.toBeChecked();
    await press("Aplicar");
    const table = await screen.findByRole("table", { name: "Gastos por categoria" });
    expect(within(table).getByRole("columnheader", { name: "Categoria" })).toBeInTheDocument();
    expect(within(table).getByRole("row", { name: /Marketing/ })).toHaveTextContent("MarketingR$ 6,00");
    expect(within(await card("Gastos por categoria")).queryByRole("button", { name: /^Ver em/ })).not.toBeInTheDocument();
  });

  it("stands still while it is saved, so that no change is lost without a word", async () => {
    await edit();
    await press("Tirar Gastos");
    let release = () => {};
    refusal = () => new Promise((resolve) => (release = () => resolve(HttpResponse.json({ data: (panels = [panelOf(saved[0].body.cards)])[0] }, { status: 201 }))));
    await press("Pronto");
    const waiting = await screen.findByRole("button", { name: "Salvando…" });
    await waitFor(() => expect(saved).toHaveLength(1));
    for (const name of ["Pôr cartão", "Cancelar", "Mover Receitas para depois", "Ajustar Receitas"])
      expect(screen.getByRole("button", { name }).closest("[inert]")).not.toBeNull();
    expect(waiting.closest("[inert]")).toBeNull();
    await press("Mover Receitas para depois");
    expect(titles()[0]).toBe("Receitas");
    release();
    expect(await screen.findByRole("button", { name: "Editar painel" })).toBeInTheDocument();
  });

  it("changed again after a lost answer, goes over what it had sent itself", async () => {
    await edit();
    await press("Tirar Gastos");
    refusal = () => {
      panels = [panelOf(saved[0].body.cards)];
      return HttpResponse.error();
    };
    await press("Pronto");
    await screen.findByRole("alert");
    refusal = undefined;
    await press("Tirar Resultado");
    await press("Tirar todos");
    await press("Pronto");
    expect(await screen.findByRole("button", { name: "Editar painel" })).toBeInTheDocument();
    expect(saved.map(({ method, body }) => [method, body.version])).toEqual([["POST", undefined], ["PUT", 1]]);
  });

  it("does not forget a lost answer when the person puts everything back", async () => {
    panels = [panelOf([{ id: "a", kind: "numbers", title: "Clientes novos", width: 3, height: 4, chart: "number", source: "customers", measures: ["count"] }])];
    const [before] = panels;
    await edit();
    await press("Ajustar Clientes novos");
    await userEvent.selectOptions(screen.getByLabelText("Largura no computador"), "Linha inteira");
    await press("Aplicar");
    refusal = () => {
      panels = [panelOf(saved[0].body.cards, 2)];
      return HttpResponse.error();
    };
    await press("Pronto");
    await screen.findByRole("alert");
    refusal = undefined;
    await press("Ajustar Clientes novos");
    await userEvent.selectOptions(screen.getByLabelText("Largura no computador"), "Um quarto da linha");
    await press("Aplicar");
    await press("Pronto");
    await screen.findByRole("button", { name: "Editar painel" });
    expect(saved.at(-1)?.body).toMatchObject({ version: 2, cards: [{ id: "a", width: before.cards[0].width }] });
  });

  it("reads the panel again when the person gives up after a lost answer", async () => {
    await edit();
    await press("Tirar Gastos");
    refusal = () => {
      panels = [panelOf(saved[0].body.cards)];
      return HttpResponse.error();
    };
    await press("Pronto");
    await screen.findByRole("alert");
    await press("Cancelar");
    await press("Descartar");
    await waitFor(() => expect(titles()).toHaveLength(7));
    expect(screen.getByRole("button", { name: "Editar painel" })).toBeInTheDocument();
  });

  it("does not close a new editing when the reading of the one given up arrives late", async () => {
    await edit();
    await press("Tirar Gastos");
    refusal = () => HttpResponse.error();
    await press("Pronto");
    await screen.findByRole("alert");
    let release = () => {};
    reread = new Promise((resolve) => (release = resolve));
    await press("Cancelar");
    await press("Descartar");
    await press("Editar painel");
    await press("Tirar Resultado");
    await press("Tirar todos");
    const before = titles();
    panels = [panelOf([])];
    await act(async () => {
      release();
      await new Promise((resolve) => setTimeout(resolve, 50));
    });
    expect(screen.getByRole("heading", { name: "Editar painel" })).toBeInTheDocument();
    expect(titles()).toEqual(before);
  });

  it("stays in one month that the person chooses, which leaves when the card is drawn by month", async () => {
    const months = monthsUntil(businessDate());
    panels = [panelOf([{ id: "a", kind: "numbers", title: "Clientes novos", width: 3, height: 4, chart: "number", source: "customers", measures: ["count"], period: "2019-05" }])];
    await edit();
    await press("Ajustar Clientes novos");
    // An older one than the list has is still there.
    expect(screen.getByLabelText("Período")).toHaveDisplayValue("Escolher o mês");
    expect(screen.getByLabelText("Qual mês")).toHaveDisplayValue("maio de 2019");
    await userEvent.selectOptions(screen.getByLabelText("Período"), "Este mês");
    expect(screen.queryByLabelText("Qual mês")).not.toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("Período"), "Escolher o mês");
    expect(screen.getByLabelText("Qual mês")).toHaveValue(months[12]);
    await userEvent.click(screen.getByRole("radio", { name: "Colunas por mês" }));
    expect(screen.getByLabelText("Período")).toHaveDisplayValue("Este ano");
    expect(within(screen.getByLabelText("Período")).queryByRole("option", { name: "Escolher o mês" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Número" }));
    await userEvent.selectOptions(screen.getByLabelText("Período"), "Escolher o mês");
    await userEvent.selectOptions(screen.getByLabelText("Qual mês"), months[3]);
    await press("Aplicar");
    await press("Pronto");
    await waitFor(() => expect(saved).toHaveLength(1));
    expect(saved[0].body.cards[0].period).toBe(months[3]);
  });

  it("offers no period to a card that it would not change", async () => {
    panels = [panelOf([{ id: "late", kind: "numbers", title: "Aluguéis em atraso", width: 1, height: 1, chart: "number", source: "rental_month", measures: ["late"], period: "this_month" }])];
    await edit();
    await press("Ajustar Aluguéis em atraso");
    expect(screen.getByLabelText("Largura no computador")).toBeInTheDocument();
    expect(screen.queryByLabelText("Período")).not.toBeInTheDocument();
  });

  it.each([
    ["Barras", "bar"],
    ["Rosca", "donut"],
    ["Tabela", "table"],
  ] as const)("a part without a value is not zero, as %s", async (_, chart) => {
    panels = [panelOf([{ id: "a", kind: "numbers", title: "Por etapa", width: 2, height: 2, chart, source: "open_deals", measures: ["count"], group_by: "stage" }])];
    answers = [{ ...ok, id: "a", unit: "cents", group_label: "Etapa", columns: [column("Valor", 5000)], rows: [part("Visita", 5000), { ...part("Proposta", 0), values: [null] }] }];
    open();
    await waitFor(async () => expect(await card("Por etapa")).toHaveTextContent(/PropostaAinda sem valor/));
    expect(await card("Por etapa")).not.toHaveTextContent("R$ 0,00");
  });

  it.each([
    ["account", ""],
    ["agency", "Todos os imóveis da imobiliária."],
    ["captured", "Só os imóveis em que você é o captador."],
  ] as const)("says which properties are counted: %s", async (counted, text) => {
    panels = [panelOf([{ id: "a", kind: "numbers", title: "Imóveis por situação", width: 2, height: 2, chart: "bar", source: "properties", measures: ["count"], group_by: "status" }])];
    answers = [{ ...ok, id: "a", unit: "count", group_label: "Situação", columns: [column("Imóveis", 2)], rows: [part("Disponível", 2)], counted }];
    open();
    await waitFor(async () => expect(await card("Imóveis por situação")).toHaveTextContent(/Disponível2/));
    if (text) expect(await card("Imóveis por situação")).toHaveTextContent(text);
    else expect(await card("Imóveis por situação")).not.toHaveTextContent(/imobiliária|captador/);
    await press("Baixar em planilha: Imóveis por situação");
    const file = vi.mocked(downloadCsv).mock.lastCall![1];
    if (text) expect(file).toContain(`"${text}"`);
    else expect(file).not.toMatch(/imobiliária|captador/);
  });

  it.each([
    ["account", "Só os disponíveis e os reservados."],
    ["agency", "Os disponíveis e os reservados de toda a imobiliária."],
    ["captured", "Só os disponíveis e os reservados em que você é o captador."],
  ] as const)("says that by type only the ones on offer are counted: %s", async (counted, text) => {
    panels = [panelOf([{ id: "a", kind: "numbers", title: "Imóveis por tipo", width: 6, height: 8, chart: "bar", source: "properties", measures: ["count"], group_by: "property_category" }])];
    answers = [{ ...ok, id: "a", unit: "count", group_label: "Tipo", columns: [column("Quantidade", 2)], rows: [part("Casa", 2)], counted }];
    open();
    await waitFor(async () => expect(await card("Imóveis por tipo")).toHaveTextContent(new RegExp(`Casa2${text.replace(".", "\\.")}$`)));
  });

  it("puts the money of the deals beside how many they are, and saves what the server takes", async () => {
    me.properties_enabled = true;
    permissions = [...permissions, "property:read"];
    await edit();
    const names = ["Saldo do período", "Negócios abertos", "Valor em negociação", "Valor em negociação por etapa", "Valor fechado", "Valor perdido por motivo", "Imóveis por finalidade", "Imóveis por tipo"];
    for (const name of names) {
      await press("Pôr cartão");
      await press(`Pôr: ${name}`);
      await waitFor(async () => expect(await card(name)).toHaveFocus());
    }
    await press("Pronto");
    await waitFor(() => expect(saved).toHaveLength(1));
    expect(saved[0].body.cards.slice(8).map(({ source, measures, group_by, chart, period }) => [source, measures?.[0], group_by, chart, period])).toEqual([
      ["finance_results", "balance", undefined, "number", "this_month"],
      ["open_deals", "count", undefined, "number", undefined],
      ["open_deals", "value", undefined, "number", undefined],
      ["open_deals", "value", "stage", "bar", undefined],
      ["closed_deals", "value", undefined, "number", "this_month"],
      ["lost_deals", "value", "reason", "bar", undefined],
      ["properties", "count", "purpose", "donut", undefined],
      ["properties", "count", "property_category", "bar", undefined],
    ]);
  });

  describe("the formula", () => {
    const field = () => screen.getByRole("combobox", { name: "Fórmula" });
    const shown = () => within(screen.getByRole("region", { name: "Como vai ficar" })).getByRole("status");
    async function create() {
      await edit();
      await card("Receitas");
      await waitFor(async () => expect(await card("Receitas")).toHaveTextContent("R$"));
      await press("Pôr cartão");
      await press(/^Criar com fórmula/);
      await waitFor(() => expect(field()).toHaveFocus());
    }

    it("is written with the names offered, shows its result and enters the panel", async () => {
      await create();
      expect(screen.queryByRole("alert")).not.toBeInTheDocument();
      await userEvent.keyboard("rec");
      expect(screen.getByRole("option", { name: /^Receitas cart/, selected: true })).toBeInTheDocument();
      expect(field()).toHaveAttribute("aria-activedescendant", screen.getAllByRole("option")[0].id);
      await userEvent.keyboard("{Enter}-ga{Enter}");
      expect(field()).toHaveValue("=[Receitas]-[Gastos]");
      expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
      await waitFor(() => expect(shown()).toHaveTextContent(/R\$ [\d.,]+/));
      expect(screen.getByRole("radio", { name: "Dinheiro (R$)" })).toBeChecked();
      await press("Pôr no painel");
      await waitFor(async () => expect(await card("Minha conta")).toHaveFocus());
      expect(await card("Minha conta")).toHaveTextContent("=[Receitas]-[Gastos]");
      await press("Pronto");
      await waitFor(() => expect(saved).toHaveLength(1));
      expect(saved[0].body.cards.at(-1)).toEqual({ id: "c9", kind: "formula", title: "Minha conta", width: 3, height: 4, text: "={income}-{expense}", format: "money" });
    });

    it("says what is wrong below the field, and does not enter the panel until it is right", async () => {
      await create();
      await press("Pôr no painel");
      expect(field()).toHaveAccessibleDescription(/^Escreva uma fórmula/);
      expect(field()).toHaveFocus();
      await userEvent.keyboard("PROCV(1)");
      await waitFor(() => expect(field()).toHaveAccessibleDescription(/Não conhecemos a função PROCV/));
      expect(shown()).toHaveTextContent("O resultado aparece quando a fórmula estiver certa.");
      await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: /^Quanto sobra de cada receita.*SE/ }));
      expect(field()).toHaveValue("=SE([Receitas]=0; 0; [Resultado]/[Receitas])");
      await waitFor(() => expect(shown()).toHaveTextContent(/%$/));
      expect(field()).toHaveAttribute("aria-invalid", "false");
    });

    it("closes only the suggestions with the first Escape", async () => {
      await create();
      await userEvent.keyboard("rec{Escape}");
      expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
      expect(screen.getByRole("dialog", { name: "Criar com fórmula" })).toBeInTheDocument();
      expect(field()).toHaveValue("=rec");
    });

    it("opens with only the field, the result, the title and the button, and says what is closed", async () => {
      await create();
      const closed = [...document.querySelectorAll("details")];
      expect(closed.map(({ open }) => open)).toEqual([false, false, false, false]);
      expect(closed.map((each) => each.querySelector("summary")?.textContent)).toEqual([
        "Exemplos prontos",
        "Usar um cartão",
        "Funções",
        expect.stringMatching(/^Formato e tamanhoNúmero · /),
      ]);
      await userEvent.click(screen.getByText("Exemplos prontos"));
      await press(/^Quanto sobra de cada receita ?=/);
      expect(closed[3]).toHaveTextContent("Porcentagem (%)");
      expect(screen.getByLabelText("Título")).toBeVisible();
      expect(screen.getByLabelText("Título")).toHaveValue("Quanto sobra de cada receita");
    });

    it("gives back the formula that an example replaced, and keeps the title that the person wrote", async () => {
      await create();
      const title = screen.getByLabelText("Título");
      await userEvent.click(screen.getByText("Exemplos prontos"));
      const examples = within(screen.getByRole("dialog"));
      const example = (name: RegExp) => userEvent.click(examples.getByRole("button", { name }));
      // Nothing written yet: nothing to give back, and the title follows the example.
      await example(/^Quanto sobra de cada receita ?=/);
      expect(screen.queryByRole("button", { name: "Desfazer" })).not.toBeInTheDocument();
      await userEvent.clear(field());
      await userEvent.type(field(), "=[[Receitas]*2");
      await example(/^Quanto sobra de cada receita ?=/);
      expect(field()).toHaveValue("=SE([Receitas]=0; 0; [Resultado]/[Receitas])");
      expect(examples.getByText("O exemplo entrou no lugar da sua fórmula.")).toBeInTheDocument();
      await press("Desfazer");
      expect(field()).toHaveValue("=[Receitas]*2");
      expect(field()).toHaveFocus();
      expect(title).toHaveValue("Quanto sobra de cada receita");
      expect(screen.queryByRole("button", { name: "Desfazer" })).not.toBeInTheDocument();
      await userEvent.clear(title);
      await userEvent.type(title, "Meu dobro");
      await example(/^Quanto sobra de cada receita ?=/);
      expect(title).toHaveValue("Meu dobro");
      // Who goes on writing keeps the example.
      await userEvent.type(field(), "*2");
      expect(screen.queryByRole("button", { name: "Desfazer" })).not.toBeInTheDocument();
    });

    it("is changed by the names of now, and refuses to depend on itself", async () => {
      await edit();
      await press("Ajustar Quanto sobra de cada receita");
      expect(field()).toHaveValue("=SE([Receitas]=0; 0; [Resultado]/[Receitas])");
      await userEvent.clear(field());
      await userEvent.type(field(), "=[[Quanto sobra de cada receita]+1");
      await waitFor(() => expect(field()).toHaveAccessibleDescription(/depende dela mesma/));
    });

    it("cites the card that was chosen among others with its own title", async () => {
      const formula = (id: string, text: string): Card => ({ id, kind: "formula", title: "Minha conta", width: 3, height: 4, text, format: "number" });
      panels = [panelOf([formula("f1", "=1"), formula("f2", "=20"), formula("f3", "=300")])];
      await edit();
      await userEvent.click(screen.getAllByRole("button", { name: "Ajustar Minha conta" })[0]);
      await userEvent.clear(field());
      await userEvent.type(field(), "=min");
      expect(within(screen.getByRole("listbox", { name: "Sugestões" })).getAllByRole("option").map(({ textContent }) => textContent)).toEqual([
        expect.stringMatching(/^Minha conta \(2\)/),
        expect.stringMatching(/^Minha conta \(3\)/),
        expect.stringMatching(/^MÍNIMO/),
      ]);
      await userEvent.keyboard("{Escape}");
      await userEvent.clear(field());
      await userEvent.type(field(), "=");
      await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: /^Minha conta \(3\)/, hidden: true }));
      await waitFor(() => expect(shown()).toHaveTextContent("300"));
      await press("Aplicar");
      await press("Pronto");
      await waitFor(() => expect(saved).toHaveLength(1));
      expect(saved[0].body.cards[0].text).toBe("={f3}");
    });

    it("waits for the saving when it uses a card that was not read", async () => {
      await edit();
      await press("Pôr cartão");
      await press("Pôr: Clientes novos");
      await press("Ajustar Quanto sobra de cada receita");
      await userEvent.clear(field());
      await userEvent.type(field(), "=[[Clientes novos]*2");
      await waitFor(() => expect(shown()).toHaveTextContent("O resultado aparece quando você tocar em Pronto."));
    });
  });

  it("gives each card as a spreadsheet, from what is on the screen, and none to a card without numbers", async () => {
    answers = [
      money("income", "Receitas", 100000),
      { ...ok, id: "expense", state: "no_access", unit: null, columns: [] },
      { ...ok, id: "result", state: "failed", unit: null, columns: [] },
      { ...ok, ...month, id: "categories", unit: "cents", group_label: "Categoria", columns: [column("Gastos", 600)], rows: [part("Marketing", 600), { ...part("Equipe", 0), values: [null] }] },
    ];
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Baixar em planilha: Gastos por categoria" }));
    expect(vi.mocked(downloadCsv).mock.lastCall).toEqual(["imobflix-gastos-por-categoria.csv", '\ufeff"Categoria";"Gastos"\r\n"Marketing";6,00\r\n"Equipe";\r\n\r\n"Período: dezembro de 2026."\r\n"Só o efetivado."\r\n']);
    await press("Baixar em planilha: Receitas");
    expect(vi.mocked(downloadCsv).mock.lastCall).toEqual(["imobflix-receitas.csv", '\ufeff"Cartão";"Valor"\r\n"Receitas";1000,00\r\n\r\n"Período: dezembro de 2026."\r\n"Só o efetivado."\r\n']);
    // Without access, failed, and the formula that calculates with them.
    expect(screen.getAllByRole("button", { name: /^Baixar/ })).toHaveLength(2);
    await press("Editar painel");
    expect(screen.queryByRole("button", { name: /^Baixar/ })).not.toBeInTheDocument();
  });

  it("says in the file, and never in its name, of which book the card is", async () => {
    books = [{ id: "empresa", name: '=Livro "novo"' }, { id: "pessoal", name: "Pessoal" }];
    answers = [money("income", "Receitas", 100000)];
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Baixar em planilha: Receitas" }));
    const [name, file] = vi.mocked(downloadCsv).mock.lastCall!;
    expect(name).toBe("imobflix-receitas.csv");
    expect(file.split("\r\n").slice(-4)).toEqual(['"Período: dezembro de 2026."', '"Só o efetivado."', '"Livro: =Livro ""novo"""', ""]);
  });
});

describe("only a part of the numbers", () => {
  const optionsOf = (label: string) => within(screen.getByLabelText(label)).getAllByRole("option").map(({ textContent }) => textContent);
  const spent = (filter: Card["filter"]): Card => ({
    id: "a", kind: "numbers", title: "Gastos", width: 3, height: 4, chart: "number", source: "finance_results", measures: ["expense"], period: "this_month", filter: { book_id: "empresa", ...filter },
  });

  it("counts one category and what is pending, says both on the card, and never saves the name", async () => {
    panels = [panelOf([spent({})])];
    answers = [money("a", "Gastos", 90_000)];
    await edit();
    await press("Ajustar Gastos");
    await screen.findByRole("option", { name: "Marketing" });
    // Only the ones of expenses.
    expect(optionsOf("Categoria")).toEqual(["Todas", "Marketing"]);
    await userEvent.selectOptions(screen.getByLabelText("Categoria"), "Marketing");
    await userEvent.click(screen.getByRole("checkbox", { name: "Contar também o que está pendente" }));
    await press("Aplicar");
    expect(await card("Gastos")).toHaveTextContent("MarketingO número aparece quando você tocar em Pronto.");
    await press("Pronto");
    await waitFor(async () => expect(await card("Gastos")).toHaveTextContent("dezembro de 2026 · efetivado e pendente · MarketingR$ 900,00"));
    expect(saved[0].body.cards[0].filter).toEqual({ book_id: "empresa", category_id: "marketing", with_pending: true });
    expect(asked.at(-1)?.[0].filter).toEqual({ book_id: "empresa", category_id: "marketing", with_pending: true });
    expect(JSON.stringify(saved)).not.toContain("Marketing");
    await press("Baixar em planilha: Gastos");
    expect(vi.mocked(downloadCsv).mock.lastCall![1].split("\r\n").slice(-4)).toEqual(['"Período: dezembro de 2026."', '"Efetivado e pendente."', '"Só: Marketing"', ""]);
  });

  it("still says that it counts one category when that one is not in the list any more", async () => {
    panels = [panelOf([spent({ category_id: "removida" })])];
    answers = [money("a", "Gastos", 90_000)];
    await edit();
    await waitFor(async () => expect(await card("Gastos")).toHaveTextContent("só uma categoria"));
    await press("Ajustar Gastos");
    await screen.findByRole("option", { name: "Marketing" });
    expect(screen.getByLabelText("Categoria")).toHaveDisplayValue("Como está agora");
  });

  it("without access says nothing of the category, and does not ask for its name", async () => {
    const names = vi.fn(() => HttpResponse.json({ error: { code: "forbidden", message: "Sem acesso" } }, { status: 403 }));
    panels = [panelOf([spent({ category_id: "marketing" })])];
    answers = [{ ...ok, id: "a", state: "no_access", unit: null, columns: [] }];
    open();
    server.use(http.get("*/api/finance/books/:book/catalog", names));
    await waitFor(async () => expect(await card("Gastos")).toHaveTextContent(/^GastosVocê não tem mais acesso a estes dados\.$/));
    expect(names).not.toHaveBeenCalled();
  });

  it("says that a stage may have been removed, which the server answers as without access", async () => {
    panels = [panelOf([{ id: "a", kind: "numbers", title: "Negócios abertos", width: 3, height: 4, chart: "number", source: "open_deals", measures: ["count"], filter: { stage_id: "removida" } }])];
    answers = [{ ...ok, id: "a", state: "no_access", unit: null, columns: [] }];
    open();
    await waitFor(async () => expect(await card("Negócios abertos")).toHaveTextContent(/^Negócios abertosEsta etapa foi excluída ou você não tem mais acesso a ela\.$/));
  });

  it("offers a category only where one fits, and lets it go with its book", async () => {
    books.push({ id: "pessoal", name: "Pessoal" });
    panels = [panelOf([spent({ category_id: "marketing" }), { ...spent({}), id: "b", title: "Resultado", measures: ["result"] }])];
    answers = [money("a", "Gastos", 90_000), money("b", "Resultado", 10)];
    await edit();
    await press("Ajustar Resultado");
    expect(screen.queryByLabelText("Categoria")).not.toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await press("Ajustar Gastos");
    await userEvent.selectOptions(screen.getByLabelText("Livro"), "Pessoal");
    expect(screen.getByLabelText("Categoria")).toHaveDisplayValue("Todas");
    await press("Aplicar");
    await press("Pronto");
    await waitFor(() => expect(saved).toHaveLength(1));
    expect(saved[0].body.cards[0].filter).toEqual({ book_id: "pessoal" });
  });

  it("counts the open deals of one stage", async () => {
    panels = [panelOf([{ id: "a", kind: "numbers", title: "Valor em negociação", width: 3, height: 4, chart: "number", source: "open_deals", measures: ["value"] }])];
    answers = [{ ...ok, id: "a", unit: "cents", columns: [column("Valor", 90_000)] }];
    const stages = [{ id: "visita", name: "Visita", kind: "open" }, { id: "contrato", name: "Contrato", kind: "documentation", funnel: "rent" }];
    await edit();
    server.use(http.get("*/api/stages", () => HttpResponse.json({ data: stages })));
    await press("Ajustar Valor em negociação");
    await screen.findByRole("option", { name: "Visita" });
    // The numbers are of sales only.
    expect(optionsOf("Etapa")).toEqual(["Todas", "Visita"]);
    await userEvent.selectOptions(screen.getByLabelText("Etapa"), "Visita");
    await press("Aplicar");
    await press("Pronto");
    await waitFor(async () => expect(await card("Valor em negociação")).toHaveTextContent("agora · VisitaR$ 900,00"));
    expect(saved[0].body.cards[0].filter).toEqual({ stage_id: "visita" });
  });
});

describe("several panels", () => {
  const sales: Card = { id: "sales", kind: "numbers", title: "Negócios fechados", width: 3, height: 4, chart: "number", source: "closed_deals", measures: ["count"], period: "this_month" };
  const two = () => [panelOf([sales], 1, { id: "a", name: "Vendas" }), panelOf([{ ...sales, id: "new", title: "Clientes novos", source: "customers" }], 5, { id: "b", name: "Clientes" })];
  const openName = () => screen.getByRole("heading", { level: 1 }).textContent;
  const waitForPanel = (name: string) => screen.findByRole("heading", { level: 1, name });
  const nameField = () => screen.getByRole("textbox", { name: "Nome" });
  const rename = async (name: string) => {
    await userEvent.clear(nameField());
    await userEvent.type(nameField(), name);
  };
  // It waits for the credit cards of the book.
  const create = async () => userEvent.click(await screen.findByRole("button", { name: "Criar painel" }));
  async function start() {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Novo painel" }));
  }

  it("starts from a ready arrangement of what the person opens, each with its own drawing", async () => {
    await start();
    const names = ["Visão geral", "Dinheiro do mês", "Vendas e clientes", "Vazio"];
    expect(screen.getAllByRole("radio").map((option) => option.getAttribute("value"))).toEqual(names);
    const drawings = names.map((name) => screen.getByRole("radio", { name }).parentElement?.querySelector("svg")?.innerHTML);
    expect(new Set(drawings).size).toBe(names.length);
    await userEvent.click(screen.getByRole("radio", { name: "Vendas e clientes" }));
    expect(nameField()).toHaveValue("Vendas e clientes");
    expect(screen.getByText(/^Vem com: Negócios fechados, Clientes novos, /)).toBeInTheDocument();
    await create();
    await waitForPanel("Vendas e clientes");
    expect(saved).toHaveLength(1);
    expect(saved[0]).toMatchObject({ method: "POST", body: { name: "Vendas e clientes" } });
    expect(titles()).toEqual(["Negócios fechados", "Clientes novos", "Negócios abertos por etapa", "Negócios fechados por mês", "Perdidos por motivo", "Clientes por origem"]);
    // One panel: nothing to choose.
    expect(screen.queryByRole("combobox", { name: "Painel aberto" })).not.toBeInTheDocument();
  });

  it("puts the chosen book and its credit card in the arrangement", async () => {
    books.push({ id: "pessoal", name: "Pessoal" });
    creditCards.pessoal = [{ id: "roxo", name: "Cartão Roxo", invoice: { due_on: "2027-01-12" } }];
    await start();
    await userEvent.click(screen.getByRole("radio", { name: "Dinheiro do mês" }));
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Livro" }), "Pessoal");
    await create();
    await waitForPanel("Dinheiro do mês");
    const { cards } = saved[0].body;
    expect(cards.find(({ id }) => id === "invoice")?.filter).toEqual({ book_id: "pessoal", card_id: "roxo" });
    expect(cards.every(({ kind, filter }) => kind === "formula" || filter?.book_id === "pessoal")).toBe(true);
  });

  it("copies the open panel, without what the server would refuse, with a name that is not taken", async () => {
    const formula: Card = { id: "f", kind: "formula", title: "Conta", width: 3, height: 4, text: "={x}*2", format: "number" };
    panels = [panelOf([sales, { id: "x", kind: "unknown", width: 3, height: 4 }, formula], 1, { name: "Vendas" }), panelOf([], 1, { id: "b", name: "Cópia de Vendas" })];
    await start();
    await userEvent.click(screen.getByRole("radio", { name: "Cópia deste painel" }));
    await create();
    await waitForPanel("Cópia de Vendas 2");
    expect(saved[0].body.cards).toEqual([sales]);
    expect(screen.getByRole("combobox", { name: "Painel aberto" })).toHaveDisplayValue("Cópia de Vendas 2");
  });

  it("opens the one of the address, switches, and opens the first when the address has another", async () => {
    panels = two();
    open("?painel=b");
    await waitForPanel("Clientes");
    const links = within(screen.getByRole("navigation", { name: "Meus painéis" }));
    expect(links.getByRole("link", { name: "Vendas" })).toHaveAttribute("href", "/painel?painel=a");
    expect(links.getByRole("link", { name: "Clientes" })).toHaveAttribute("aria-current", "page");
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Painel aberto" }), "Vendas");
    expect(openName()).toBe("Vendas");
    await waitFor(() => expect(asked.at(-1)?.map(({ id }) => id)).toEqual(["sales"]));
    cleanup();
    open("?painel=apagado");
    await waitForPanel("Vendas");
  });

  it("goes on editing the same panel when the address changes, and saves only that one", async () => {
    panels = two();
    open("?painel=b");
    await userEvent.click(await screen.findByRole("button", { name: "Editar painel" }));
    expect(screen.queryByRole("combobox", { name: "Painel aberto" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Novo painel" })).not.toBeInTheDocument();
    await press("Tirar Clientes novos");
    await press("Voltar do navegador");
    expect(screen.getByRole("heading", { name: "Editar painel" })).toBeInTheDocument();
    expect(openName()).toBe("Clientes");
    await press("Pronto");
    expect(await screen.findByRole("button", { name: "Editar painel" })).toBeInTheDocument();
    expect(saved).toEqual([{ method: "PUT", id: "b", body: { version: 5, name: "Clientes", cards: [] } }]);
    expect(openName()).toBe("Clientes");
  });

  it("changes only the name, and keeps what was typed when the panel changed in another place", async () => {
    panels = two();
    open("?painel=b");
    await userEvent.click(await screen.findByRole("button", { name: "Opções do painel" }));
    await rename("  Meus   clientes ");
    refusal = () => HttpResponse.json({ error: { code: "conflict", message: "Mudou" } }, { status: 409 });
    await press("Salvar");
    expect(await screen.findByRole("alert")).toHaveTextContent("Nada foi salvo: este painel mudou em outro lugar.");
    refusal = undefined;
    panels = [panels[0], { ...panels[1], version: 6, cards: [sales] }];
    await press("Recarregar");
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
    await press("Salvar");
    await waitForPanel("Meus clientes");
    expect(saved.at(-1)).toEqual({ method: "PUT", id: "b", body: { version: 6, name: "Meus clientes", cards: [sales] } });
  });

  it("does not undo the name that was given in another place, when the person changed only what opens first", async () => {
    panels = two();
    const client = open("?painel=b");
    await userEvent.click(await screen.findByRole("button", { name: "Opções do painel" }));
    panels = [panels[0], { ...panels[1], version: 6, name: "Do outro aparelho" }];
    await act(() => client.refetchQueries({ queryKey: ["dashboards", "panels"] }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Abrir este painel primeiro" }));
    await press("Salvar");
    await waitForPanel("Do outro aparelho");
    expect(saved).toEqual([]);
  });

  it.each([["Pronto", "Clientes"], ["Cancelar", "Vendas"]])("without a change, after the address changed, %s opens %s", async (button, name) => {
    panels = two();
    open("?painel=b");
    await userEvent.click(await screen.findByRole("button", { name: "Editar painel" }));
    await press("Voltar do navegador");
    await press(button);
    expect(await screen.findByRole("button", { name: "Editar painel" })).toBeInTheDocument();
    expect(openName()).toBe(name);
    expect(saved).toEqual([]);
  });

  it("does not bring back, with a new name, a panel that was erased in another place", async () => {
    const said = vi.spyOn(toast, "error");
    panels = two();
    open("?painel=b");
    await userEvent.click(await screen.findByRole("button", { name: "Opções do painel" }));
    await rename("Meus clientes");
    panels = [panels[0]];
    await press("Salvar");
    await waitForPanel("Vendas");
    expect(said).toHaveBeenCalledWith("Este painel foi excluído em outro lugar.");
    expect(saved.map(({ method }) => method)).toEqual(["PUT"]);
    await waitFor(() => expect(screen.queryByRole("link", { name: "Clientes" })).not.toBeInTheDocument());
    said.mockRestore();
  });

  it("keeps the name of the panel that is being changed when it is erased in another place", async () => {
    panels = two();
    const client = open("?painel=b");
    await userEvent.click(await screen.findByRole("button", { name: "Editar painel" }));
    panels = [panels[0]];
    await act(() => client.refetchQueries({ queryKey: ["dashboards", "panels"] }));
    expect(openName()).toBe("Clientes");
  });

  it("says why the name of a panel with a card of a newer version cannot be changed, and where to take the card out", async () => {
    panels = [panelOf([sales, { id: "x", kind: "unknown", width: 3, height: 4 }])];
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Opções do painel" }));
    expect(nameField()).toHaveAttribute("readonly");
    expect(nameField()).toHaveAccessibleDescription("Este painel tem um cartão de uma versão mais nova. Para mudar o nome, tire esse cartão em Editar painel.");
  });

  it("opens, and says that the choice was not kept, in a browser that keeps nothing", async () => {
    const said = vi.spyOn(toast, "warning");
    // Only what this page keeps: the session has its own key.
    const blocked = (key: string) => {
      if (key.startsWith("dashboards:")) throw new DOMException("Blocked", "SecurityError");
    };
    const reading = vi.spyOn(Storage.prototype, "getItem").mockImplementation((key) => {
      blocked(key);
      return null;
    });
    const writing = vi.spyOn(Storage.prototype, "setItem").mockImplementation(blocked);
    try {
      panels = two();
      open("?painel=b");
      await userEvent.click(await screen.findByRole("button", { name: "Opções do painel" }));
      await userEvent.click(screen.getByRole("checkbox", { name: "Abrir este painel primeiro" }));
      await press("Salvar");
      await waitForPanel("Clientes");
      expect(said).toHaveBeenCalledWith("Este navegador não guardou qual painel abre primeiro.");
    } finally {
      for (const spy of [reading, writing, said]) spy.mockRestore();
    }
  });

  it("keeps the one that opens first apart for each person and each account", async () => {
    panels = two();
    open("?painel=b");
    await userEvent.click(await screen.findByRole("button", { name: "Opções do painel" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Abrir este painel primeiro" }));
    await press("Salvar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    for (const [id, account, name] of [["bia", "conta", "Vendas"], ["ana", "outra", "Vendas"], ["ana", "conta", "Clientes"]]) {
      cleanup();
      me = { ...me, id, account };
      open();
      // The panels may come before the person, who says which one is first.
      await screen.findByRole("button", { name: "Opções do painel" });
      expect(openName()).toBe(name);
    }
  });

  it.each([
    ["sees properties", true, "property:read", true],
    ["has them turned off", false, "property:read", false],
    ["has no permission", true, "customer:write", false],
  ])("offers the arrangement of properties to who %s: %s", async (_, properties_enabled, permission, isOffered) => {
    me.properties_enabled = properties_enabled;
    permissions = [...permissions, permission];
    await start();
    expect(screen.getByRole("radio", { name: "Vendas e clientes" })).toBeInTheDocument();
    expect(screen.queryAllByRole("radio", { name: "Imóveis" })).toHaveLength(isOffered ? 1 : 0);
  });

  it("sends a name again after a lost answer without taking its own change for another one", async () => {
    panels = two();
    open("?painel=b");
    await userEvent.click(await screen.findByRole("button", { name: "Opções do painel" }));
    await rename("Meus clientes");
    refusal = () => {
      panels = [panels[0], { ...panels[1], version: 6, name: "Meus clientes" }];
      return HttpResponse.error();
    };
    await press("Salvar");
    expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar se o painel foi salvo.");
    refusal = undefined;
    await rename("Só clientes");
    await press("Salvar");
    await waitForPanel("Só clientes");
    expect(saved.map(({ method, id, body }) => [method, id, body.version])).toEqual([["PUT", "b", 5], ["PUT", "b", 6]]);
  });

  it("asks for a name before it sends", async () => {
    panels = two();
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Opções do painel" }));
    await userEvent.clear(nameField());
    await press("Salvar");
    expect(nameField()).toHaveAccessibleDescription("Dê um nome ao painel.");
    expect(nameField()).toHaveFocus();
    expect(saved).toEqual([]);
  });

  it("opens first the one that was chosen in this browser, without sending anything", async () => {
    panels = two();
    open("?painel=b");
    await userEvent.click(await screen.findByRole("button", { name: "Opções do painel" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Abrir este painel primeiro" }));
    await press("Salvar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(saved).toEqual([]);
    cleanup();
    open();
    await waitForPanel("Clientes");
    await userEvent.click(await screen.findByRole("button", { name: "Opções do painel" }));
    expect(screen.getByText("Este é o painel que abre primeiro neste aparelho.")).toBeInTheDocument();
    cleanup();
    // Erased in another place, the oldest one opens.
    panels = [panels[0], { ...panels[1], id: "c" }];
    open();
    await waitForPanel("Vendas");
  });

  it("erases the open one after asking, and the ready panel comes back after the last, also with the first answer lost", async () => {
    panels = two();
    open("?painel=b");
    const erase = async () => {
      await userEvent.click(await screen.findByRole("button", { name: "Opções do painel" }));
      await press("Excluir painel");
    };
    await erase();
    expect(screen.getByRole("alertdialog", { name: "Excluir “Clientes”?" })).not.toHaveTextContent("painel pronto");
    await press("Excluir");
    await waitForPanel("Vendas");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    removal = () => HttpResponse.error();
    await erase();
    expect(screen.getByRole("alertdialog")).toHaveTextContent("Sem outro painel seu, volta o painel pronto.");
    await press("Excluir");
    expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar se o painel foi excluído.");
    removal = gone;
    await press("Excluir painel");
    await press("Excluir");
    expect(await card("Receitas")).toBeInTheDocument();
    expect(titles()).toHaveLength(8);
    expect(screen.queryByRole("button", { name: "Opções do painel" })).not.toBeInTheDocument();
  });

  it("says the limit in place of the form, and the words of the server when the last one was made in another place", async () => {
    const many = (count: number) => Array.from({ length: count }, (_, index) => panelOf([], 1, { id: `p${index}`, name: `Painel ${index + 1}` }));
    panels = many(10);
    await start();
    expect(screen.getByText("Você já tem 10 painéis, que é o máximo. Exclua um para criar outro.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Criar painel" })).not.toBeInTheDocument();
    cleanup();
    panels = many(9);
    await start();
    await rename("Mais um");
    const message = "Você já tem 10 painéis nesta conta. Apague um para criar outro.";
    refusal = () => HttpResponse.json({ error: { code: "dashboard_limit", message } }, { status: 409 });
    await create();
    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(nameField()).toHaveValue("Mais um");
  });

  it("sent again after a lost answer, with another name, makes no second panel", async () => {
    panels = two();
    await start();
    await userEvent.click(screen.getByRole("radio", { name: "Vazio" }));
    refusal = () => {
      panels = [...panels, panelOf(saved[0].body.cards, 1, { id: "c", name: saved[0].body.name })];
      return HttpResponse.error();
    };
    await create();
    expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar se o painel foi criado.");
    refusal = undefined;
    await rename("Outro nome");
    await create();
    await waitForPanel("Outro nome");
    expect(saved.map(({ method, id }) => [method, id])).toEqual([["POST", undefined], ["PUT", "c"]]);
    expect(panels).toHaveLength(3);
  });
});

describe("the credit card", () => {
  const blue = { id: "azul", name: "Cartão Azul", invoice: { due_on: "2027-01-12" } };
  const green = { id: "verde", name: "Cartão Verde", invoice: { due_on: "2027-01-08" } };
  const saidOf = (id: string, title: string, card_id = "azul", measure: "to_pay" | "available" = "to_pay"): Card => ({
    id, kind: "numbers", title, width: 6, height: 7, chart: "number", source: "credit_card", measures: [measure], filter: { book_id: "empresa", card_id },
  });
  const creditCard = async (change: Partial<CreditCard> = {}) => {
    panels = [panelOf([saidOf("c1", "Fatura do cartão")])];
    answers = [ofCredit("c1", change)];
    open();
    await screen.findByText("Cartão Azul");
    return card("Fatura do cartão");
  };

  it("is in the ready panel, the one that is due first, in one reading", async () => {
    creditCards.empresa = [blue, green];
    answers.push(ofCredit("invoice", { name: "Cartão Verde" }));
    open();
    const box = await card("Fatura do cartão");
    await waitFor(() => expect(box).toHaveTextContent("Cartão Verde"));
    expect(titles().indexOf("Fatura do cartão")).toBe(4);
    expect(box).toHaveTextContent(/fatura de janeiro de 2027AbertaR\$ 1\.340,00Fecha em 05\/01\/2027 · Vence em 12\/01\/2027Disponível R\$ 4\.800,00 de R\$ 8\.000,00/);
    expect(within(box).getByRole("link", { name: "Ver faturas de Cartão Verde" })).toHaveAttribute("href", "/financeiro/cartoes?livro=empresa&cartao=verde&fatura=2027-01-05");
    expect(asked).toHaveLength(1);
    // The server refuses a period, and a credit card without its book or itself.
    expect(asked[0].find(({ id }) => id === "invoice")).toEqual({ id: "invoice", source: "credit_card", measures: ["to_pay"], filter: { book_id: "empresa", card_id: "verde" } });
  });

  it("does not keep the ready panel closed when the list of them fails", async () => {
    creditCards.empresa = undefined;
    open();
    await waitFor(async () => expect(await card("Receitas")).toHaveTextContent("R$ 10.000,00"));
    expect(screen.queryByRole("region", { name: "Fatura do cartão" })).not.toBeInTheDocument();
  });

  it("says what was already paid, and a limit that was exceeded", async () => {
    const box = await creditCard({ available: -35_000, invoice: { ...invoice, status: "late", total: 134_000, pending: 9_000, settled: 125_000 } });
    expect(box).toHaveTextContent("AtrasadaR$ 90,00 a pagar de R$ 1.340,00. O restante já foi pago.");
    expect(box).toHaveTextContent("Limite ultrapassadoDisponível −menos R$ 350,00 de R$ 8.000,00");
  });

  it("has no state when the invoice closed with nothing in it", async () => {
    const box = await creditCard({ invoice: { ...invoice, status: null, total: 0, pending: 0, pending_count: 0 } });
    expect(box).toHaveTextContent("fatura de janeiro de 2027R$ 0,00");
  });

  it("without access has one sentence, with no name, number or link", async () => {
    panels = [panelOf([saidOf("c1", "Fatura do cartão")])];
    answers = [{ ...ok, id: "c1", state: "no_access", unit: null, columns: [] }];
    open();
    const box = await card("Fatura do cartão");
    await waitFor(() => expect(box).toHaveTextContent(/^Fatura do cartãoEste cartão de crédito foi excluído ou você não tem mais acesso a ele\.$/));
    expect(within(box).queryByRole("link")).not.toBeInTheDocument();
  });

  it("says in the file which invoice and which book it is of, and nothing of them in its name", async () => {
    await creditCard();
    await press("Baixar em planilha: Fatura do cartão");
    const [name, file] = vi.mocked(downloadCsv).mock.lastCall!;
    expect(name).toBe("imobflix-fatura-do-cartao.csv");
    expect(file.split("\r\n").slice(1)).toEqual([
      '"Fatura do cartão";1340,00', "", '"Cartão de crédito: Cartão Azul"',
      '"Fatura de janeiro de 2027, aberta. Fecha em 05/01/2027 e vence em 12/01/2027."', '"Livro: Empresa Exemplo"', "",
    ]);
  });

  it("is put with a touch, one row for each, and the formula tells two of them apart", async () => {
    creditCards.empresa = [blue, green];
    panels = [panelOf([saidOf("c1", "Fatura do cartão")])];
    answers = [ofCredit("c1")];
    await edit();
    await press("Pôr cartão");
    const sheet = within(screen.getByRole("dialog", { name: "Pôr cartão" }));
    expect(await sheet.findByText(/Já está no painel/)).toHaveTextContent(/^Quanto falta pagar/);
    await userEvent.click(sheet.getByRole("button", { name: "Pôr: Fatura do cartão: Cartão Verde" }));
    await waitFor(() => expect(screen.getAllByRole("region", { name: "Fatura do cartão" })).toHaveLength(2));
    expect(screen.getAllByRole("region", { name: "Fatura do cartão" })[1]).toHaveTextContent("Cartão VerdeO número aparece quando você tocar em Pronto.");
    await press("Pôr cartão");
    await press(/^Criar com fórmula/);
    expect(screen.getByRole("button", { name: "Fatura do cartão · Cartão Azul" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Fatura do cartão (2) · Cartão Verde" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await press("Pronto");
    await waitFor(() => expect(saved).toHaveLength(1));
    // The name of the credit card is never saved.
    expect(saved[0].body.cards[1]).toEqual({ ...saidOf("c2", "Fatura do cartão", "verde") });
    expect(JSON.stringify(saved)).not.toContain("Cartão Verde");
  });

  it("asks for another one when the book changes, and saves a change of only the credit card", async () => {
    books.push({ id: "pessoal", name: "Pessoal" });
    creditCards = { empresa: [blue, green], pessoal: [{ ...blue, id: "roxo", name: "Cartão Roxo" }] };
    panels = [panelOf([saidOf("c1", "Fatura do cartão")])];
    answers = [ofCredit("c1")];
    await edit();
    await press("Ajustar Fatura do cartão");
    const sheet = within(screen.getByRole("dialog", { name: "Ajustar cartão" }));
    expect(sheet.queryByLabelText("Período")).not.toBeInTheDocument();
    await userEvent.selectOptions(sheet.getByLabelText("Livro"), "Pessoal");
    await sheet.findByRole("option", { name: "Cartão Roxo" });
    await userEvent.click(sheet.getByRole("button", { name: "Aplicar" }));
    expect(sheet.getByText("Escolha um cartão de crédito.")).toBeInTheDocument();
    await userEvent.selectOptions(sheet.getByLabelText("Livro"), "Empresa Exemplo");
    await sheet.findByRole("option", { name: "Cartão Verde" });
    await userEvent.selectOptions(sheet.getByLabelText("Qual cartão de crédito"), "Cartão Verde");
    await userEvent.click(sheet.getByRole("button", { name: "Aplicar" }));
    await press("Pronto");
    await waitFor(() => expect(saved).toHaveLength(1));
    expect(saved[0].body.cards[0].filter).toEqual({ book_id: "empresa", card_id: "verde" });
  });

  it("without any leads to where one is registered, and a failed list may be asked again", async () => {
    creditCards.empresa = undefined;
    await edit();
    await press("Pôr cartão");
    const area = within(within(screen.getByRole("dialog", { name: "Pôr cartão" })).getByRole("region", { name: "Cartão de crédito" }));
    expect(await area.findByText("Não foi possível carregar os cartões.")).toBeInTheDocument();
    creditCards.empresa = [];
    await userEvent.click(area.getByRole("button", { name: "Tentar novamente" }));
    expect(await area.findByText("Nenhum cartão neste livro.")).toBeInTheDocument();
    expect(area.getByRole("link", { name: "Cadastrar cartão" })).toHaveAttribute("href", "/financeiro/ajustes?livro=empresa&secao=cartoes");
  });
});
