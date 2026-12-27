import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { downloadCsv } from "@/lib/formula/csv";
import { server } from "@/test/server";
import { allBooks, atWidth, entryOf, marketing, openEntries, people, press, proLabore, resetScene, scene } from "../test-scene";

vi.mock("@/lib/formula/csv", async (load) => ({ ...(await load<typeof import("@/lib/formula/csv")>()), downloadCsv: vi.fn() }));
vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro/lancamentos",
  useSearchParams: () => new URLSearchParams(),
  useRouter: () => ({ push: vi.fn() }),
}));

const button = "Baixar em planilha";
const header =
  '"Data";"Descrição";"Grupo";"Categoria";"Subcategoria";"Forma";"Conta ou cartão";"Situação";"Valor";"Valor cancelado";"Observação"';
const totals = { income: 0, expense: 0, investment: 0, redemption: 0, contribution: 0, withdrawal: 0 };
const saved = () => {
  const [name, content] = vi.mocked(downloadCsv).mock.lastCall!;
  return { name, lines: content.slice(1, -2).split("\r\n") };
};

let asked: Record<string, string>[];
// What the file reads. The list of the screen stays short.
let every: typeof scene.entries | undefined;

/** Answers only the readings of the file, in pages, and leaves those of the list to the scene. */
function answerFile(before?: (page: number) => Response | void | Promise<Response | void>) {
  server.use(
    http.get("*/api/finance/books/:book/entries", async ({ request }) => {
      const search = Object.fromEntries(new URL(request.url).searchParams);
      if (search.per_page !== "100") return undefined;
      asked.push(search);
      const page = Number(search.page);
      const refused = await before?.(page);
      if (refused) return refused;
      const all = every ?? scene.entries;
      return HttpResponse.json({
        data: all.slice((page - 1) * 100, page * 100),
        meta: { page, per_page: 100, total: scene.total ?? all.length },
        totals,
      });
    }),
  );
}

const many = (count: number) => Array.from({ length: count }, (_, index) => entryOf(`n${index}`));
const refusal = (status: number) => HttpResponse.json({ error: { code: "refused_here", message: "x" } }, { status });

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  vi.mocked(downloadCsv).mockClear();
  atWidth(false);
  resetScene();
  asked = [];
  every = undefined;
  return () => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  };
});

it("writes each entry with its accents, its sign and nothing that runs", async () => {
  scene.entries = [
    entryOf("a", {
      description: 'Anúncio "Verão"; fachada',
      subcategory: { id: proLabore, name: "Pró-labore" },
      account: { id: "conta", name: "Banco Exemplo" },
      amount: 123_456,
      note: "Primeira linha\nsegunda",
    }),
    entryOf("b", { description: "=1+1", group: "income", category: { id: people, name: "@Vendas" }, amount: 5, note: "+55" }),
    entryOf("c", { description: "-10", status: "cancelled", payment_method: "credit_card", card: { id: "c", name: "Cartão Azul" } }),
    entryOf("d", { description: "Transferência com outro livro", group: "withdrawal", status: "pending", has_hidden_side: true }),
  ];
  openEntries();
  answerFile();
  await press(button);
  expect(await screen.findByText("Arquivo baixado.")).toBeInTheDocument();
  expect(saved()).toEqual({
    name: "imobflix-lancamentos-de-dezembro-de-2026.csv",
    lines: [
      header,
      '"10/12/2026";"Anúncio ""Verão""; fachada";"Gasto";"Marketing";"Pró-labore";"Pix";"Banco Exemplo";"Efetivado";-1234,56;;"Primeira linha\nsegunda"',
      `"10/12/2026";"'=1+1";"Receita";"'@Vendas";;"Pix";;"Efetivado";0,05;;"'+55"`,
      `"10/12/2026";"'-10";"Gasto";"Marketing";;"Cartão de crédito";"Cartão Azul";"Cancelado";;-500,00;`,
      '"10/12/2026";"Transferência com outro livro";"Retirada";"Marketing";;"Pix";;"Aguardando";-500,00;;',
      "",
      '"Período: dezembro de 2026."',
      '"Livro: Imobiliária Exemplo"',
    ],
  });
});

it("asks for the filters in use, from the first page, and says that they were used", async () => {
  scene.total = 45;
  openEntries("?livro=empresa&ano=2026&mes=todos&busca=luz&situacao=aguardando&pagina=2");
  await screen.findByText(/Página 2 de 3/);
  scene.total = undefined;
  answerFile();
  await press(button);
  await screen.findByText("Arquivo baixado.");
  expect(asked).toEqual([{ year: "2026", text: "luz", status: "pending", page: "1", per_page: "100" }]);
  expect(saved().name).toBe("imobflix-lancamentos-de-2026.csv");
  expect(saved().lines.slice(-3)).toEqual([
    '"Período: 2026."',
    '"Livro: Imobiliária Exemplo"',
    '"Só os lançamentos dos filtros escolhidos."',
  ]);
});

it("says that the file is of one commission", async () => {
  openEntries(`?livro=empresa&ano=2026&mes=12&comissao=${marketing}`);
  answerFile();
  await press(button);
  await screen.findByText("Arquivo baixado.");
  expect(asked).toEqual([{ commission: marketing, page: "1", per_page: "100" }]);
  expect(saved().name).toBe("imobflix-lancamentos-de-uma-comissao.csv");
  expect(saved().lines.slice(-2)).toEqual([
    '"Só os lançamentos de uma comissão, de todas as datas."',
    '"Livro: Imobiliária Exemplo"',
  ]);
});

it("brings every page, in the order of the list, and reads them again to compare", async () => {
  every = many(250);
  openEntries();
  answerFile();
  await press(button);
  await screen.findByText("Arquivo baixado.");
  expect(asked.map(({ page }) => page)).toEqual(["1", "2", "3", "1", "2"]);
  const names = saved().lines.slice(1, 251).map((line) => line.split(";")[1]);
  expect(names).toEqual(many(250).map(({ description }) => `"${description}"`));
});

it.each([
  ["is edited", (all: typeof scene.entries) => all.map((entry, index) => (index === 5 ? { ...entry, version: 4, amount: 1 } : entry))],
  ["goes away while another arrives", (all: typeof scene.entries) => [...all.slice(0, 5), ...all.slice(6), entryOf("novo")]],
])("saves nothing when an entry %s while the pages are read, and saves on the next press", async (_, change) => {
  every = many(250);
  openEntries();
  let changes = 0;
  answerFile((page) => {
    if (page === 2 && changes++ === 0) every = change(many(250));
  });
  await press(button);
  expect(
    await screen.findByText("Os lançamentos mudaram enquanto a planilha era preparada. Baixe de novo."),
  ).toBeInTheDocument();
  expect(downloadCsv).not.toHaveBeenCalled();
  await press(button);
  await waitFor(() => expect(downloadCsv).toHaveBeenCalledOnce());
});

it("saves nothing when a page comes with fewer entries than it says", async () => {
  openEntries();
  answerFile();
  await screen.findByRole("button", { name: button });
  scene.total = 3;
  await press(button);
  await screen.findByText(/^Os lançamentos mudaram/);
  expect(downloadCsv).not.toHaveBeenCalled();
});

it("refuses more than 5.000 entries in the first answer, and takes 5.000", async () => {
  scene.total = 5_001;
  openEntries();
  answerFile();
  await press(button);
  expect(
    await screen.findByText("São mais de 5.000 lançamentos, o limite da planilha. Escolha um mês ou use um filtro."),
  ).toBeInTheDocument();
  expect(asked).toHaveLength(1);
  expect(downloadCsv).not.toHaveBeenCalled();
  scene.total = undefined;
  every = many(5_000);
  await press(button);
  await waitFor(() => expect(downloadCsv).toHaveBeenCalledOnce());
  expect(asked).toHaveLength(1 + 50 + 49);
});

it("saves nothing when a page is refused halfway", async () => {
  every = many(250);
  openEntries();
  answerFile((page) => (page === 2 ? refusal(403) : undefined));
  await press(button);
  expect(await screen.findByText("Você não tem permissão para fazer isso.")).toBeInTheDocument();
  expect(downloadCsv).not.toHaveBeenCalled();
});

it("shows that the book is gone when it is lost before the download", async () => {
  openEntries();
  await screen.findByRole("button", { name: button });
  scene.books = allBooks.slice(1);
  server.use(http.get("*/api/finance/books/empresa/entries", () => refusal(404)));
  await press(button);
  expect(await screen.findByText("Livro não encontrado")).toBeInTheDocument();
  expect(downloadCsv).not.toHaveBeenCalled();
});

it("shows that the book is gone when it is lost between two pages", async () => {
  every = many(250);
  openEntries();
  answerFile((page) => {
    if (page !== 2) return;
    scene.books = allBooks.slice(1);
    server.use(http.get("*/api/finance/books/empresa/entries", () => refusal(404)));
    return refusal(404);
  });
  await press(button);
  expect(await screen.findByText("Livro não encontrado")).toBeInTheDocument();
  expect(asked.map(({ page }) => page)).toEqual(["1", "2"]);
  expect(downloadCsv).not.toHaveBeenCalled();
});

const picker = (name: string) => screen.getByRole("combobox", { name });

it.each([
  ["filter", () => userEvent.selectOptions(picker("Grupo"), "Receita"), '"Só os lançamentos dos filtros escolhidos."'],
  ["period", () => press("Próximo mês"), '"Período: janeiro de 2027."'],
  ["book", () => userEvent.selectOptions(picker("Livro"), "pessoal"), '"Livro: Pessoal Exemplo"'],
])("saves only the new list when the %s changes while it reads", async (_, change, note) => {
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  atWidth(true);
  // The other book is read first: with its list at hand, nothing leaves the screen in the change.
  openEntries("?livro=pessoal&ano=2026&mes=12");
  await screen.findByRole("button", { name: button });
  await userEvent.selectOptions(picker("Livro"), "empresa");
  await waitFor(() => expect(picker("Livro")).toHaveValue("empresa"));
  answerFile(() => held);
  await press(button);
  await waitFor(() => expect(asked).toHaveLength(1));
  await change();
  await screen.findByRole("button", { name: button });
  release();
  await press(button);
  await waitFor(() => expect(downloadCsv).toHaveBeenCalled());
  await screen.findByRole("button", { name: button });
  expect(asked).toHaveLength(2);
  expect(downloadCsv).toHaveBeenCalledOnce();
  expect(saved().lines).toContain(note);
});

it("takes one press while it reads, keeps the focus, and gives up when the person leaves", async () => {
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  const { leave, comeBack } = openEntries();
  answerFile(() => held);
  await press(button);
  const waiting = await screen.findByRole("button", { name: "Preparando…" });
  expect(waiting).toHaveFocus();
  expect(waiting).toHaveAttribute("aria-disabled", "true");
  expect(within(waiting.parentElement!).getByRole("status")).toHaveTextContent("Preparando…");
  await userEvent.click(waiting);
  await waitFor(() => expect(asked).toHaveLength(1));
  leave();
  release();
  comeBack();
  const ready = await screen.findByRole("button", { name: button });
  expect(within(ready.parentElement!).getByRole("status")).toBeEmptyDOMElement();
  expect(asked).toHaveLength(1);
  expect(downloadCsv).not.toHaveBeenCalled();
});

it("is not there without entries", async () => {
  scene.entries = [];
  openEntries();
  await screen.findByText("Nenhum lançamento em dezembro de 2026");
  expect(screen.queryByRole("button", { name: button })).not.toBeInTheDocument();
});

it("is not there for the one entry of a link", async () => {
  scene.entries = [entryOf(proLabore)];
  openEntries(`?livro=empresa&ano=2026&mes=12&lancamento=${proLabore}`);
  await screen.findByRole("button", { name: `Lançamento ${proLabore}` });
  expect(screen.queryByRole("button", { name: button })).not.toBeInTheDocument();
});
