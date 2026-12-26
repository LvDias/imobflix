import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { account, allBooks, atWidth, card, entryOf, marketing, openEntries, people, press, proLabore, resetScene, scene } from "../test-scene";

vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro/lancamentos",
  useSearchParams: () => new URLSearchParams(),
  useRouter: () => ({ push: vi.fn() }),
}));

const lastSearch = () => Object.fromEntries(scene.searches.at(-1) ?? []);
const base = { year: "2026", month: "12", page: "1", per_page: "20" };

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  vi.restoreAllMocks();
  atWidth(false);
  resetScene();
  return () => vi.useRealTimers();
});

describe("filters in the address", () => {
  it("opens the search that the notices link to", async () => {
    openEntries("?livro=empresa&ano=2026&mes=9&busca=Aluguel");
    expect(await screen.findByRole("button", { name: "Lançamento a" })).toBeInTheDocument();
    expect(lastSearch()).toEqual({ ...base, month: "9", text: "Aluguel" });
    expect(screen.getByRole("searchbox", { name: "Buscar" })).toHaveValue("Aluguel");
  });

  it("reads every filter the summary links to", async () => {
    openEntries("?livro=empresa&ano=2026&mes=todos&grupo=receita,gasto&situacao=contados");
    await screen.findByRole("button", { name: "Lançamento a" });
    expect(lastSearch()).toEqual({ year: "2026", page: "1", per_page: "20", group: "income,expense", status: "counted" });
  });

  it("reads the group that the net worth links to", async () => {
    openEntries("?livro=empresa&ano=2026&mes=todos&grupo=investimento,resgate&situacao=efetivado");
    await screen.findByRole("button", { name: "Lançamento a" });
    expect(lastSearch()).toEqual({
      year: "2026",
      page: "1",
      per_page: "20",
      group: "investment,redemption",
      status: "settled",
    });
  });

  it("reads category, subcategory, method and card, and ignores what it does not know", async () => {
    openEntries(
      `?livro=empresa&ano=2026&mes=12&categoria=${people}&subcategoria=${proLabore}&forma=cartao-de-credito&origem=cartao-${card}&grupo=nada&situacao=x&pagina=-3`,
    );
    await screen.findByRole("button", { name: "Lançamento a" });
    expect(lastSearch()).toEqual({ ...base, category: people, subcategory: proLabore, payment_method: "credit_card", card });
  });

  it("shows the entries of one commission in every date, and goes back to the month", async () => {
    openEntries(`?livro=empresa&ano=2026&mes=12&comissao=${marketing}`);
    await screen.findByRole("button", { name: "Lançamento a" });
    expect(lastSearch()).toEqual({ commission: marketing, page: "1", per_page: "20" });
    expect(screen.queryByRole("combobox", { name: "Mês" })).not.toBeInTheDocument();
    await press("Ver todos os lançamentos");
    await waitFor(() => expect(lastSearch()).toEqual(base));
    expect(screen.getByRole("combobox", { name: "Mês" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Lista de lançamentos" })).toHaveFocus();
  });

  it.each([
    ["a payment", {}, "Gastos−menos R$ 500,00"],
    ["a cancelled one", { status: "cancelled" as const }, undefined],
  ])("shows the one entry of the link, %s, and goes back to the month", async (_, change, total) => {
    scene.entries = [entryOf(proLabore, change), entryOf(people)];
    openEntries(`?livro=empresa&ano=2026&mes=12&lancamento=${proLabore}`);
    await screen.findByRole("button", { name: `Lançamento ${proLabore}` });
    expect(screen.queryByRole("button", { name: `Lançamento ${people}` })).not.toBeInTheDocument();
    expect(screen.queryByText("Gastos")?.parentElement?.textContent).toBe(total);
    expect(screen.getByText("Só o lançamento que você abriu.")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Mês" })).not.toBeInTheDocument();
    expect(scene.searches).toEqual([]);
    await press("Ver todos os lançamentos");
    expect(await screen.findByRole("button", { name: `Lançamento ${people}` })).toBeInTheDocument();
    expect(lastSearch()).toEqual(base);
    expect(screen.getByRole("combobox", { name: "Mês" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Lista de lançamentos" })).toHaveFocus();
  });

  it("leaves the one entry of the link for a search in the month", async () => {
    openEntries(`?livro=empresa&ano=2026&mes=12&lancamento=${proLabore}`);
    await screen.findByText("Só o lançamento que você abriu.");
    await userEvent.type(screen.getByRole("searchbox", { name: "Buscar" }), "luz");
    await waitFor(() => expect(lastSearch()).toEqual({ ...base, text: "luz" }));
    expect(screen.queryByText("Só o lançamento que você abriu.")).not.toBeInTheDocument();
  });

  it("leaves the one entry of the link with Aplicar on the phone", async () => {
    scene.entries = [entryOf(proLabore), entryOf(people)];
    openEntries(`?livro=empresa&ano=2026&mes=12&lancamento=${proLabore}`);
    await screen.findByText("Só o lançamento que você abriu.");
    await press("Filtros");
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    await userEvent.selectOptions(within(sheet).getByLabelText("Situação"), "Aguardando");
    await press("Aplicar");
    expect(await screen.findByRole("button", { name: `Lançamento ${people}` })).toBeInTheDocument();
    expect(lastSearch()).toEqual({ ...base, status: "pending" });
    expect(screen.queryByText("Só o lançamento que você abriu.")).not.toBeInTheDocument();
  });

  it("says that the entry of the link is gone, without losing the book", async () => {
    scene.entries = [];
    openEntries(`?livro=empresa&ano=2026&mes=12&lancamento=${proLabore}`);
    expect(await screen.findByText("Não encontramos este lançamento")).toBeInTheDocument();
    await press("Ver todos os lançamentos");
    expect(await screen.findByText("Nenhum lançamento em dezembro de 2026")).toBeInTheDocument();
  });

  it("finds out that the book is gone when its entry is not there", async () => {
    scene.entries = [];
    const { client } = openEntries(`?livro=empresa&ano=2026&mes=12&lancamento=${proLabore}`);
    await screen.findByText("Não encontramos este lançamento");
    scene.books = allBooks.slice(1);
    await client.refetchQueries({ queryKey: ["finance", "empresa", "entries"] });
    expect(await screen.findByText("Livro não encontrado")).toBeInTheDocument();
  });

  it("applies the search after typing, back on page 1, and announces the count", async () => {
    scene.total = 45;
    openEntries("?livro=empresa&ano=2026&mes=12&pagina=2");
    await screen.findByText(/Página 2 de 3/);
    await userEvent.type(screen.getByRole("searchbox", { name: "Buscar" }), "luz");
    await waitFor(() => expect(lastSearch()).toEqual({ ...base, text: "luz" }));
    expect(await screen.findByText("45 lançamentos.")).toBeInTheDocument();
  });

  it("on the phone applies the draft only with Aplicar", async () => {
    openEntries();
    await press("Filtros");
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    await userEvent.selectOptions(await within(sheet).findByLabelText("Categoria"), "Pessoas");
    await userEvent.selectOptions(within(sheet).getByLabelText("Subcategoria"), "Pró-labore");
    await userEvent.selectOptions(within(sheet).getByLabelText("Conta ou cartão"), "Banco Exemplo");
    expect(scene.searches.every((search) => !search.has("category"))).toBe(true);
    await press("Aplicar");
    await waitFor(() => expect(lastSearch()).toEqual({ ...base, category: people, subcategory: proLabore, account }));
    await press("Filtros (3)");
    await press("Limpar filtros");
    await waitFor(() => expect(lastSearch()).toEqual(base));
  });

  it("from 768 px applies on change and drops a category of another group", async () => {
    atWidth(true);
    openEntries(`?livro=empresa&ano=2026&mes=12&categoria=${marketing}`);
    await screen.findByRole("option", { name: "Marketing" });
    await userEvent.selectOptions(screen.getByLabelText("Grupo"), "Receita");
    await waitFor(() => expect(lastSearch()).toEqual({ ...base, group: "income" }));
    const more = screen.getByRole("button", { name: "Mais filtros" });
    expect(more).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(more);
    await userEvent.selectOptions(screen.getByLabelText("Forma"), "Boleto");
    await waitFor(() => expect(lastSearch()).toEqual({ ...base, group: "income", payment_method: "boleto" }));
  });
});

describe("list", () => {
  it("shows the totals of the whole filter and leaves out the groups with nothing", async () => {
    scene.totals = { income: 99_999_999_999, expense: 1 };
    openEntries();
    const term = await screen.findByText("Receitas");
    const totals = term.closest("dl");
    expect(totals).toHaveTextContent("mais R$ 999.999.999,99");
    expect(totals).toHaveTextContent("menos R$ 0,01");
    expect(totals).not.toHaveTextContent("Aportes");
    expect(screen.queryByText(/^Cancelados aparecem/)).not.toBeInTheDocument();
  });

  it.each([false, true])("says the situation that is not the usual one, and what does not add up (wide: %s)", async (wide) => {
    atWidth(wide);
    scene.entries = [
      entryOf("feito"),
      entryOf("livre", { status: "pending" }),
      entryOf("cartao", { status: "pending", card: { id: card, name: "Cartão Azul" } }),
      entryOf("fora", { status: "cancelled" }),
    ];
    openEntries();
    expect(await screen.findByText("Cancelados aparecem na lista, mas não somam.")).toBeInTheDocument();
    const [settled, free, onCard, cancelled] = scene.entries.map(
      ({ description }) => screen.getByRole("button", { name: description }).closest<HTMLElement>("li, tr")!,
    );
    expect(within(settled).getByText("Efetivado")).toHaveClass("sr-only");
    for (const row of [free, onCard]) expect(row).toHaveTextContent("Aguardando");
    expect(within(cancelled).getByText("Cancelado")).not.toHaveClass("sr-only");
  });

  it.each([false, true])("offers to settle only what may be settled here (wide: %s)", async (wide) => {
    atWidth(wide);
    scene.entries = [
      entryOf("livre", { status: "pending" }),
      entryOf("cartao", { status: "pending", card: { id: card, name: "Cartão Azul" } }),
      entryOf("ligado", { status: "pending", is_linked: true }),
      entryOf("oculto", { status: "pending", has_hidden_side: true }),
      entryOf("feito"),
    ];
    openEntries();
    expect(await screen.findAllByRole("button", { name: /^Marcar como efetivado/ })).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Marcar como efetivado: Lançamento livre" })).toBeInTheDocument();
  });

  it("settles with another date and the version on the screen", async () => {
    scene.entries = [entryOf("livre", { status: "pending", date: "2026-01-10" })];
    openEntries();
    await press("Marcar como efetivado: Lançamento livre");
    const sheet = await screen.findByRole("dialog", { name: "Marcar como efetivado" });
    expect(within(sheet).getByLabelText("Data")).toHaveValue("2026-01-10");
    await userEvent.click(within(sheet).getByRole("button", { name: "Marcar como efetivado" }));
    expect(await screen.findByText("Lançamento efetivado.")).toBeInTheDocument();
    expect(scene.sent).toEqual([
      { method: "POST", path: "books/empresa/entries/livre/settlement", body: { version: 3, date: "2026-01-10" }, query: "" },
    ]);
  });

  it("tells an empty month from a filter with nothing", async () => {
    scene.entries = [];
    scene.totals = {};
    openEntries("?livro=empresa&ano=2026&mes=12");
    expect(await screen.findByText("Nenhum lançamento em dezembro de 2026")).toBeInTheDocument();
    for (const name of ["Importar extrato, OFX ou CSV", "Importar extrato"]) {
      expect(screen.getByRole("link", { name })).toHaveAttribute(
        "href",
        "/financeiro/importar?livro=empresa&ano=2026&mes=12",
      );
    }
    await userEvent.type(screen.getByRole("searchbox", { name: "Buscar" }), "x{Enter}");
    expect(await screen.findByText("Nada em dezembro de 2026")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Importar extrato" })).not.toBeInTheDocument();
    await press("Limpar filtros");
    expect(await screen.findByText("Nenhum lançamento em dezembro de 2026")).toBeInTheDocument();
    expect(screen.getByRole("searchbox", { name: "Buscar" })).toHaveFocus();
  });
});

describe("a search that finds nothing in the period", () => {
  const offers = () => screen.queryAllByRole("button", { name: /^Buscar em/ }).map(({ textContent }) => textContent);
  const inYear = (year: number) => `Buscar em todo o ano de ${year}`;

  it("looks in the whole year with the same search, and then in the one before", async () => {
    scene.entries = [];
    openEntries("?livro=empresa&ano=2026&mes=12&busca=luz&pagina=2");
    expect(await screen.findByText("Nada em dezembro de 2026")).toBeInTheDocument();
    expect(screen.getByText("A busca olha só o período escolhido.")).toBeInTheDocument();
    expect(offers()).toEqual([inYear(2026)]);
    await press(inYear(2026));
    await waitFor(() => expect(lastSearch()).toEqual({ year: "2026", page: "1", per_page: "20", text: "luz" }));
    expect(screen.getByRole("searchbox", { name: "Buscar" })).toHaveValue("luz");
    expect(screen.getByRole("heading", { name: "Lista de lançamentos" })).toHaveFocus();
    expect(await screen.findByText("Nada em 2026")).toBeInTheDocument();
    expect(offers()).toEqual([inYear(2025)]);
  });

  it("offers the year before too on 5 January", async () => {
    vi.setSystemTime(new Date("2027-01-05T15:00:00Z"));
    scene.entries = [];
    openEntries("?livro=empresa&busca=luz&situacao=aguardando");
    expect(await screen.findByText("Nada em janeiro de 2027 com esses filtros")).toBeInTheDocument();
    expect(offers()).toEqual([inYear(2027), inYear(2026)]);
    scene.entries = [entryOf("a")];
    await press(inYear(2026));
    expect(await screen.findByRole("button", { name: "Lançamento a" })).toBeInTheDocument();
    expect(lastSearch()).toEqual({ year: "2026", page: "1", per_page: "20", text: "luz", status: "pending" });
    expect(screen.getByText("1 lançamento.")).toBeInTheDocument();
  });

  it("offers the whole year below what it found in the month, and not again in the year", async () => {
    scene.entries = [entryOf("a")];
    openEntries("?livro=empresa&ano=2026&mes=12&busca=luz&situacao=aguardando");
    const found = await screen.findByRole("button", { name: "Lançamento a" });
    expect(screen.getByText("Esta busca olhou só dezembro de 2026.")).toBeInTheDocument();
    expect(offers()).toEqual([inYear(2026)]);
    const offer = screen.getByRole("button", { name: inYear(2026) });
    expect(found.compareDocumentPosition(offer)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    await userEvent.click(offer);
    await waitFor(() =>
      expect(lastSearch()).toEqual({ year: "2026", page: "1", per_page: "20", text: "luz", status: "pending" }),
    );
    expect(screen.getByRole("heading", { name: "Lista de lançamentos" })).toHaveFocus();
    await waitFor(() => expect(offers()).toEqual([]));
  });

  it("offers no other year below a list without a search", async () => {
    scene.entries = [entryOf("a")];
    openEntries("?livro=empresa&ano=2026&mes=12&situacao=aguardando");
    await screen.findByRole("button", { name: "Lançamento a" });
    expect(offers()).toEqual([]);
  });

  it("offers no other year without a search", async () => {
    scene.entries = [];
    openEntries("?livro=empresa&ano=2026&mes=12&situacao=aguardando");
    expect(await screen.findByText("Nenhum lançamento com esses filtros")).toBeInTheDocument();
    expect(offers()).toEqual([]);
  });
});

describe("coming from another page", () => {
  it("opens Mais ações, and closes it out of the address", async () => {
    openEntries("?livro=empresa&ano=2026&mes=12&novo=acoes");
    const sheet = await screen.findByRole("dialog", { name: "Mais ações" });
    await userEvent.click(within(sheet).getByRole("button", { name: "Transferência entre livros" }));
    expect(await screen.findByRole("dialog", { name: "Transferência entre livros" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it.each([
    [card, "Hoje · Cartão Azul · Aguardando"],
    [marketing, "Hoje · Sem conta · Efetivado"],
  ])("starts the new entry on the card of the address, when the book has it (%s)", async (id, filled) => {
    localStorage.clear();
    openEntries(`?livro=empresa&ano=2026&mes=12&origem=cartao-${id}&novo=1`);
    const sheet = await screen.findByRole("dialog", { name: "Novo lançamento" });
    expect(await within(sheet).findByText(filled)).toBeInTheDocument();
  });
});
