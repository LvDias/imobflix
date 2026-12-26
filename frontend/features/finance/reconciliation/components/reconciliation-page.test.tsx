import { useEffect } from "react";
import { QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { useQueryState } from "nuqs";
import { NuqsTestingAdapter, type UrlUpdateEvent } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { successOf } from "@/test/contract";
import { server } from "@/test/server";
import { dayDifference } from "../texts";
import { ReconciliationPage } from "./reconciliation-page";

type Schemas = components["schemas"];
type Entry = Schemas["EntryDto"];
type Row = Schemas["ReconciledEntryDto"];

vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro/conciliacao",
  useSearchParams: () => new URLSearchParams(),
}));

const idOf = (number: number) => `0193e0a0-0000-7000-8000-${String(number).padStart(12, "0")}`;
const [income, contribution, company, account] = [1, 2, 3, 4].map(idOf);

const entry = (id: string, more: Partial<Entry> = {}): Entry => ({
  id,
  version: 3,
  date: "2026-12-18",
  description: `Lançamento ${id}`,
  group: "withdrawal",
  category: { id: "retiradas", name: "Retiradas dos sócios" },
  payment_method: "pix",
  amount: 600_000,
  status: "settled",
  frequency: "once",
  origin: "statement",
  is_linked: false,
  has_hidden_side: false,
  ...more,
});
const personalEntry = (id: string, date: string) =>
  entry(id, { date, version: 7, group: "income", category: { id: income, name: "Outras receitas" } });
const row = (id: string, more: Partial<Row> = {}): Row => ({ entry: entry(id), suggestions: [], ...more });

const book = (id: string, name: string, kind: Schemas["BookKindDto"]) => ({ id, name, kind, version: 1, member_ids: null });
const empresa = book("empresa", "Imobiliária Exemplo", "business");
const pessoal = book("pessoal", "Pessoal Exemplo", "personal");
const casa = book("casa", "Casa Exemplo", "personal");

type Refusal = { status: number; code: string; message: string; field?: string };
let books: Schemas["BookDto"][];
let permissions: string[];
let unpaired: Row[];
let paired: Row[];
let total: number | undefined;
let readStatus: number;
let catalogHeld: Promise<void> | undefined;
let refusal: Refusal | undefined;
let held: Promise<unknown> | undefined;
let readHeld: Promise<unknown> | undefined;
let sent: { method: string; path: string; body: Record<string, unknown> | null }[];
let reads: Record<string, string>[];
let address: URLSearchParams;

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  books = [empresa, pessoal];
  permissions = ["finance:access"];
  unpaired = [
    row("a", { suggestions: [personalEntry("p1", "2026-12-20"), personalEntry("p2", "2026-12-17")] }),
    row("b"),
  ];
  paired = [];
  total = undefined;
  readStatus = 200;
  catalogHeld = undefined;
  refusal = undefined;
  held = undefined;
  readHeld = undefined;
  sent = [];
  reads = [];
  address = new URLSearchParams();
  return () => {
    toast.dismiss();
    vi.useRealTimers();
  };
});

const sumOf = (rows: Row[], group: Entry["group"]) =>
  rows.filter((item) => item.entry.group === group).reduce((sum, item) => sum + item.entry.amount, 0);
const totalOf = (group: Entry["group"]) => ({
  total: sumOf(paired, group) + sumOf(unpaired, group),
  paired: sumOf(paired, group),
  unpaired: sumOf(unpaired, group),
});

const pairOf = (item: Row, other: Entry): Row => ({
  entry: item.entry,
  suggestions: [],
  counterpart: { transfer_id: "t1", transfer_version: "v1", book: { id: "pessoal", name: "Pessoal Exemplo" }, entry: other },
});

let setVer: (ver: string) => Promise<unknown>;
function VerControl() {
  const [, set] = useQueryState("ver");
  useEffect(() => {
    setVer = set;
  }, [set]);
  return null;
}

const write = async ({ request }: { request: Request }) => {
  const url = new URL(request.url);
  const text = await request.text();
  const body = text ? JSON.parse(text) : null;
  sent.push({ method: request.method, path: url.pathname.split("/finance/")[1] + url.search, body });
  await held;
  if (refusal) {
    const { status, ...error } = refusal;
    return HttpResponse.json({ error }, { status });
  }
  if (request.method === "DELETE") {
    unpaired = [...paired.map((item) => row(item.entry.id)), ...unpaired];
    paired = [];
  } else {
    const item = unpaired.find((one) => one.entry.id === body.entry.id);
    if (item) paired = [...paired, pairOf(item, personalEntry("p1", "2026-12-20"))];
    unpaired = unpaired.filter((one) => one !== item);
  }
  return HttpResponse.json({ data: { id: "t1", version: "v1" } }, { status: successOf(request) });
};

let client: ReturnType<typeof createQueryClient>;

function open(search = "?livro=empresa&ano=2026&mes=12") {
  client = createQueryClient();
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({ data: { id: "ana", workspace: { id: "w", role: "owner", permissions } } }),
    ),
    http.get("*/api/finance/books", () => HttpResponse.json({ data: books })),
    http.get("*/api/finance/books/pessoal/catalog", async () => {
      await catalogHeld;
      return HttpResponse.json({
        data: {
          accounts: [{ id: account, name: "Banco Pessoal", version: 1 }],
          cards: [],
          categories: [
            { id: income, name: "Outras receitas", group: "income", version: 1 },
            { id: contribution, name: "Aportes recebidos", group: "contribution", version: 1 },
            { id: company, name: "Empresa", group: "expense", version: 1 },
            { id: idOf(5), name: "Aplicações", group: "investment", version: 1 },
            { id: idOf(6), name: "Resgates", group: "redemption", version: 1 },
          ],
          subcategories: [],
          ids_with_entries: [],
        } satisfies Schemas["CatalogDto"],
      });
    }),
    http.get("*/api/finance/reconciliation", async ({ request }) => {
      const params = Object.fromEntries(new URL(request.url).searchParams);
      reads.push(params);
      await readHeld;
      if (readStatus !== 200) return HttpResponse.json({ error: { code: "x", message: "x" } }, { status: readStatus });
      const rows = params.paired === "true" ? paired : unpaired;
      const isPastEnd = total !== undefined && Number(params.page) > Math.ceil(total / 20);
      return HttpResponse.json({
        data: isPastEnd ? [] : rows,
        meta: { page: Number(params.page), per_page: 20, total: total ?? rows.length },
        totals: {
          withdrawal: totalOf("withdrawal"),
          contribution: totalOf("contribution"),
          paired_count: paired.length,
          unpaired_count: unpaired.length,
        },
      });
    }),
    http.post("*/api/finance/*", write),
    http.delete("*/api/finance/*", write),
  );
  return render(
    <QueryClientProvider client={client}>
      <NuqsTestingAdapter
        searchParams={search}
        hasMemory
        onUrlUpdate={({ searchParams }: UrlUpdateEvent) => {
          address = searchParams;
        }}
      >
        <ReconciliationPage />
        <VerControl />
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
}

const heading = (id: string) => screen.findByRole("heading", { level: 3, name: `Lançamento ${id}` });
const button = (name: string | RegExp) => screen.findByRole("button", { name });
const press = async (name: string | RegExp) => userEvent.click(await button(name));
const createFor = (id: string) => press(`Criar o lado que falta de Lançamento ${id}, 18/12/2026`);
const figure = (label: string) => screen.getByText(label, { selector: "dt" }).nextElementSibling?.textContent?.replace(/\s/g, " ");
const hold = () => {
  let release = () => {};
  const promise = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { promise, release };
};

describe("address and books", () => {
  it("opens from the link of the import and completes the address", async () => {
    open();
    await heading("a");
    expect(reads[0]).toEqual({
      company_book: "empresa",
      personal_book: "pessoal",
      year: "2026",
      paired: "false",
      page: "1",
      per_page: "20",
    });
    await waitFor(() => expect(address.get("pessoal")).toBe("pessoal"));
    expect(address.get("livro")).toBe("empresa");
  });

  it("takes the open personal book as the personal one", async () => {
    books = [empresa, pessoal, casa];
    open("?livro=casa&ano=2025");
    await heading("a");
    expect(reads.at(-1)).toMatchObject({ company_book: "empresa", personal_book: "casa", year: "2025" });
    await waitFor(() => expect(address.get("livro")).toBe("empresa"));
    expect(address.get("pessoal")).toBe("casa");
  });

  it.each(["?livro=outro", "?livro=empresa&pessoal=outro", "?livro=empresa&pessoal=empresa"])(
    "says only that the book was not found for %s",
    async (search) => {
      open(search);
      expect(await screen.findByText("Livro não encontrado")).toBeInTheDocument();
      expect(reads).toEqual([]);
      await press("Ver meus livros");
      await heading("a");
    },
  );

  it("removes everything from the screen when the access to a book ends", async () => {
    open();
    await heading("a");
    readStatus = 404;
    await press(/^Parear com Lançamento p1/);
    expect(await screen.findByText("Livro não encontrado")).toBeInTheDocument();
    expect(screen.queryByText(/Lançamento (a|p1)/)).not.toBeInTheDocument();
    expect(screen.queryByText("Pessoal Exemplo", { exact: false })).not.toBeInTheDocument();
  });

  it("asks for both books, and only who manages books can create one", async () => {
    books = [empresa];
    const { unmount } = open();
    const text = "Para conciliar, você precisa ter acesso a um livro da empresa e a um pessoal.";
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Criar livro/ })).not.toBeInTheDocument();
    expect(reads).toEqual([]);
    unmount();
    permissions = ["finance:access", "finance:manage"];
    open();
    expect(await screen.findByRole("link", { name: "Criar livro pessoal" })).toBeInTheDocument();
  });

  it("never shows the suggestions of one personal book under another", async () => {
    books = [empresa, pessoal, casa];
    open();
    await heading("a");
    const { promise, release } = hold();
    readHeld = promise;
    await userEvent.selectOptions(screen.getByLabelText("Livro pessoal"), "casa");
    await waitFor(() => expect(reads.at(-1)?.personal_book).toBe("casa"));
    expect(screen.queryByText("Lançamento p1")).not.toBeInTheDocument();
    release();
    await heading("a");
  });
});

describe("lists", () => {
  it("shows the totals of the year and the suggestions in the order of the API", async () => {
    paired = [pairOf(row("c", { entry: entry("c", { group: "contribution", amount: 187_45 }) }), entry("p9"))];
    open();
    await heading("a");
    expect(figure("Retiradas da empresa")).toBe("R$ 12.000,00");
    expect(figure("Aportes na empresa")).toBe("R$ 187,45");
    expect(figure("Com par")).toBe("R$ 187,45");
    expect(figure("Sem par (2)")).toBe("R$ 12.000,00");
    const suggestions = within(screen.getByRole("list", { name: "Mesmo valor, até 5 dias de diferença" }));
    expect(suggestions.getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      expect.stringContaining("20/12/2026 · Outras receitas · 2\u00a0dias depois"),
      expect.stringContaining("17/12/2026 · Outras receitas · 1\u00a0dia antes"),
    ]);
    expect(screen.getByText("Nenhum lançamento parecido no livro pessoal.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Sem par (2)" })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("link", { name: "Pareados (1)" })).toHaveAttribute(
      "href",
      expect.stringMatching(/pessoal=pessoal.*ver=pareados/),
    );
  });

  it("starts with the 3 nearest suggestions, and says when only the 20 nearest are there", async () => {
    unpaired = [row("a", { suggestions: Array.from({ length: 20 }, (_, day) => personalEntry(`s${day}`, "2026-12-18")) })];
    open();
    await heading("a");
    expect(screen.getAllByRole("button", { name: /^Parear com/ })).toHaveLength(3);
    expect(screen.queryByText(/^Aqui aparecem só os 20/)).not.toBeInTheDocument();
    await press("Ver mais 17 parecidos com Lançamento a, 18/12/2026");
    expect(screen.getAllByRole("button", { name: /^Parear com/ })).toHaveLength(20);
    expect(await button(/^Parear com Lançamento s3,/)).toHaveFocus();
    expect(screen.queryByRole("button", { name: /^Ver mais/ })).not.toBeInTheDocument();
    expect(screen.getByText("Aqui aparecem só os 20 de data mais próxima.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "no livro pessoal" }).getAttribute("href")).toMatch(/livro=pessoal&.*mes=todos/);
    expect(screen.queryByText(/As datas são mantidas/)).not.toBeInTheDocument();
  });

  it("tells nothing of a side the person cannot open", async () => {
    paired = [row("x", { entry: entry("x", { description: "Transferência com outro livro", has_hidden_side: true }) })];
    open("?livro=empresa&ver=pareados");
    expect(await screen.findByText(/Só quem tem acesso aos dois livros/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Desfazer/ })).not.toBeInTheDocument();
  });

  it("has a text for each empty list", async () => {
    unpaired = [];
    const first = open();
    expect(await screen.findByText("Nenhuma retirada ou aporte em 2026")).toBeInTheDocument();
    first.unmount();
    paired = [pairOf(row("a"), entry("p1"))];
    const second = open();
    expect(await screen.findByText("Tudo conciliado em 2026")).toBeInTheDocument();
    second.unmount();
    unpaired = [row("a")];
    paired = [];
    open("?livro=empresa&ver=pareados");
    expect(await screen.findByText("Nenhum par em 2026")).toBeInTheDocument();
  });

  it.each([
    ["2027-01-01T02:59:00Z", 2026],
    ["2027-01-01T03:00:00Z", 2027],
    ["2027-01-05T15:00:00Z", 2027],
  ])("leads from an empty current year to the one before, at %s", async (now, year) => {
    vi.setSystemTime(new Date(now));
    unpaired = [];
    open("?livro=empresa&pagina=2");
    await screen.findByText(`Nenhuma retirada ou aporte em ${year}`);
    await press(`Ver ${year - 1}`);
    await screen.findByText(`Nenhuma retirada ou aporte em ${year - 1}`);
    expect(reads.at(-1)).toMatchObject({ year: String(year - 1), page: "1" });
    expect(address.get("pagina")).toBeNull();
    expect(document.activeElement).not.toBe(document.body);
    // Only from the current year: an empty past one does not lead further back.
    expect(screen.queryByRole("button", { name: /^Ver 20/ })).not.toBeInTheDocument();
  });

  it("goes to the last page when the open one no longer exists", async () => {
    total = 21;
    open("?livro=empresa&pagina=3");
    await heading("a");
    expect(address.get("pagina")).toBe("2");
  });

  it("offers to try again after a failure", async () => {
    readStatus = 403;
    open();
    expect(await screen.findByText("Não foi possível carregar a conciliação.")).toBeInTheDocument();
    readStatus = 200;
    await press("Tentar novamente");
    await heading("a");
  });

  it("counts days across months", () => {
    expect(dayDifference("2026-12-30", "2027-01-02")).toBe("3\u00a0dias depois");
    expect(dayDifference("2026-03-01", "2026-02-28")).toBe("1\u00a0dia antes");
    expect(dayDifference("2026-03-01", "2026-03-01")).toBe("no mesmo dia");
  });
});

describe("pairing", () => {
  it("pairs without asking, moves the focus to the next entry and can be undone", async () => {
    open();
    await press("Parear com Lançamento p1, 20/12/2026");
    expect(await screen.findByText("Lançamentos pareados.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        method: "POST",
        path: "pairs",
        body: {
          entry: { book: "empresa", id: "a", version: 3 },
          counterpart: { book: "pessoal", id: "p1", version: 7 },
        },
      },
    ]);
    await waitFor(async () => expect(await heading("b")).toHaveFocus());
    await press("Desfazer");
    expect(await screen.findByText("Par desfeito.")).toBeInTheDocument();
    expect(sent.at(-1)).toMatchObject({ method: "DELETE", path: "transfers/t1/pair?version=v1" });
    await heading("a");
  });

  it("moves on from the block, where Safari leaves the focus of a click", async () => {
    open();
    const pair = await screen.findByRole("button", { name: "Parear com Lançamento p1, 20/12/2026" });
    pair.closest<HTMLElement>("[tabindex]")!.focus();
    expect(document.body).not.toHaveFocus();
    fireEvent.click(pair);
    await waitFor(async () => expect(await heading("b")).toHaveFocus());
  });

  it("goes to the heading of the list after the last entry", async () => {
    unpaired = [unpaired[0]];
    open();
    await press(/^Parear com Lançamento p1/);
    await screen.findByText("Tudo conciliado em 2026");
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Lançamentos sem par" })).toHaveFocus());
  });

  it("shows the reason of a refusal and reloads the suggestions", async () => {
    open();
    await heading("a");
    refusal = { status: 409, code: "refused", message: "Este lançamento já tem par." };
    unpaired = [row("a", { suggestions: [personalEntry("p2", "2026-12-17")] }), row("b")];
    await press(/^Parear com Lançamento p1/);
    expect(await screen.findByText("Este lançamento já tem par.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Lançamento p1")).not.toBeInTheDocument());
    expect(await button(/^Parear com Lançamento p2/)).toHaveAttribute("aria-disabled", "false");
  });

  it.each([
    [{ status: 409, code: "conflict", message: "x" }, /estes dados mudaram em outro lugar/],
    [{ status: 404, code: "not_found", message: "x" }, "Não encontramos este registro. Ele pode já ter sido removido ou ter saído da sua lista."],
  ])("explains a pair that changed between the readings (%o)", async (answer, text) => {
    paired = [pairOf(row("c"), personalEntry("p1", "2026-12-20"))];
    open("?livro=empresa&ver=pareados");
    refusal = answer;
    await press("Desfazer par de Lançamento c, 18/12/2026");
    await press("Desfazer par");
    expect(await screen.findByText(text)).toBeInTheDocument();
    await waitFor(() => expect(reads).toHaveLength(2));
  });

  it("never says that a pairing failed when its answer was lost, until it works", async () => {
    open();
    await heading("a");
    refusal = { status: 500, code: "internal", message: "x" };
    await press(/^Parear com Lançamento p1/);
    const doubt = "Não deu para confirmar se o lançamento de 18/12/2026 foi pareado. Confira na Conciliação antes de repetir.";
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    refusal = undefined;
    await waitFor(async () => expect(await button(/^Parear com Lançamento p1/)).toHaveAttribute("aria-disabled", "false"));
    await press(/^Parear com Lançamento p1/);
    expect(await screen.findByText("Lançamentos pareados.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
  });

  it("still says that a pairing may have been done when the next try is refused because the entry changed", async () => {
    open();
    await heading("a");
    refusal = { status: 500, code: "internal", message: "x" };
    await press(/^Parear com Lançamento p1/);
    const doubt = /^Não deu para confirmar se o lançamento de 18\/12\/2026 foi pareado\./;
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    refusal = { status: 409, code: "conflict", message: "Mudou." };
    await waitFor(async () => expect(await button(/^Parear com Lançamento p1/)).toHaveAttribute("aria-disabled", "false"));
    await press(/^Parear com Lançamento p1/);
    await waitFor(async () => expect(await button(/^Parear com Lançamento p1/)).toHaveAttribute("aria-disabled", "false"));
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    expect(screen.queryByText(/não foi salva/)).not.toBeInTheDocument();
  });

  it("takes the doubt of a pairing away when it works after the row left the screen", async () => {
    open();
    await heading("a");
    refusal = { status: 500, code: "internal", message: "x" };
    await press(/^Parear com Lançamento p1/);
    const doubt = /^Não deu para confirmar se o lançamento de 18\/12\/2026 foi pareado\./;
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    refusal = undefined;
    await act(() => setVer("pareados"));
    await waitFor(() => expect(screen.queryByRole("button", { name: /^Parear com/ })).not.toBeInTheDocument());
    await act(() => setVer("sem-par"));
    await press(/^Parear com Lançamento p1/);
    expect(await screen.findByText("Lançamentos pareados.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
  });

  it("undoes a pair after asking", async () => {
    paired = [pairOf(row("c"), personalEntry("p1", "2026-12-20"))];
    open("?livro=empresa&ver=pareados");
    await press("Desfazer par de Lançamento c, 18/12/2026");
    expect(await screen.findByText("Os dois lançamentos continuam, cada um no seu livro.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await press("Desfazer par");
    expect(await screen.findByText("Par desfeito.")).toBeInTheDocument();
    expect(sent).toEqual([{ method: "DELETE", path: "transfers/t1/pair?version=v1", body: null }]);
    expect(await screen.findByText("Nenhum par em 2026")).toBeInTheDocument();
  });

  it("sends one request while the first has no answer", async () => {
    const { promise, release } = hold();
    held = promise;
    open();
    const pair = await button(/^Parear com Lançamento p1/);
    await userEvent.dblClick(pair);
    await press(/^Parear com Lançamento p2/);
    await createFor("a");
    expect(sent).toHaveLength(1);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    release();
    await screen.findByText("Lançamentos pareados.");
  });
});

describe("what changes behind the person", () => {
  const reload = () => act(() => client.invalidateQueries({ queryKey: ["finance"] }));

  it("leaves the focus where the person took it while the pairing had no answer", async () => {
    const { promise, release } = hold();
    held = promise;
    open();
    await press(/^Parear com Lançamento p1/);
    const year = screen.getByLabelText("Ano");
    act(() => year.focus());
    release();
    await waitFor(() => expect(screen.queryByText("Lançamento a")).not.toBeInTheDocument());
    await delay(50);
    expect(year).toHaveFocus();
  });

  it("undoes the pair that was on screen when the question opened", async () => {
    paired = [pairOf(row("c"), personalEntry("p1", "2026-12-20"))];
    open("?livro=empresa&ver=pareados");
    await press("Desfazer par de Lançamento c, 18/12/2026");
    const [item] = paired;
    paired = [{ ...item, counterpart: { ...item.counterpart!, transfer_version: "v2" } }];
    await reload();
    expect(reads).toHaveLength(2);
    await press("Desfazer par");
    await waitFor(() => expect(sent.at(-1)?.path).toBe("transfers/t1/pair?version=v1"));
  });

  it("creates the side of the entry that was on screen when the sheet opened", async () => {
    open();
    await createFor("b");
    await waitFor(() => expect(screen.getByLabelText("Categoria")).toHaveValue(income));
    unpaired = [row("b", { entry: entry("b", { version: 9 }) })];
    await reload();
    expect(reads).toHaveLength(2);
    await press("Criar e parear");
    await waitFor(() => expect(sent.at(-1)?.body?.entry).toMatchObject({ id: "b", version: 3 }));
  });

  it.each([
    ["Tudo conciliado em", "", true],
    ["Nenhuma retirada ou aporte em", "", false],
    ["Nenhum par em", "&ver=pareados", false],
  ])("says '%s' only of a year that has loaded", async (text, view, hasPair) => {
    unpaired = view ? [row("a")] : [];
    paired = hasPair ? [pairOf(row("c"), personalEntry("p1", "2026-12-20"))] : [];
    open(`?livro=empresa&ano=2026${view}`);
    await screen.findByText(`${text} 2026`);
    const { promise, release } = hold();
    readHeld = promise;
    await press("Ano anterior");
    await waitFor(() => expect(reads.at(-1)?.year).toBe("2025"));
    expect(screen.queryByText(new RegExp(text))).not.toBeInTheDocument();
    release();
    await screen.findByText(`${text} 2025`);
  });

  it("does not lose the focus when the sheet is closed before the answer", async () => {
    const { promise, release } = hold();
    held = promise;
    unpaired = [row("b"), row("a")];
    open();
    await createFor("b");
    await waitFor(() => expect(screen.getByLabelText("Categoria")).toHaveValue(income));
    await press("Criar e parear");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    release();
    await screen.findByText("Lançamento criado e pareado.");
    await waitFor(async () => expect(await heading("a")).toHaveFocus());
  });

  it("does not show one list under the title of the other", async () => {
    paired = [pairOf(row("c"), personalEntry("p1", "2026-12-20"))];
    open();
    await heading("a");
    const { promise, release } = hold();
    readHeld = promise;
    await act(() => setVer("pareados"));
    await screen.findByRole("heading", { level: 2, name: "Lançamentos pareados" });
    expect(screen.queryByText("Lançamento a")).not.toBeInTheDocument();
    release();
    await heading("c");
  });
});

describe("the missing side", () => {
  it("waits for the categories when it is saved before they arrive", async () => {
    const { promise, release } = hold();
    catalogHeld = promise;
    open();
    await createFor("b");
    await press("Criar e parear");
    await button("Salvando…");
    expect(sent).toEqual([]);
    release();
    expect(await screen.findByText("Lançamento criado e pareado.")).toBeInTheDocument();
    expect(sent).toHaveLength(1);
    expect(sent[0].body).toMatchObject({ side: { book: "pessoal", category: income } });
  });

  it("comes filled in, takes only the groups that fit and creates the income", async () => {
    open();
    await createFor("b");
    const sheet = within(await screen.findByRole("dialog", { name: "Criar o lado que falta" }));
    expect(await sheet.findByText(/^Cria uma receita de R\$\s6\.000,00 em Pessoal Exemplo e liga os dois\.$/)).toBeInTheDocument();
    const category = await sheet.findByLabelText("Categoria");
    await waitFor(() => expect(category).toHaveValue(income));
    expect(within(category).getAllByRole("option").map(({ textContent }) => textContent)).toEqual([
      "Escolha uma categoria",
      "Aportes recebidos",
      "Outras receitas",
    ]);
    await userEvent.selectOptions(category, contribution);
    expect(sheet.getByText(/^Cria um aporte de/)).toBeInTheDocument();
    await userEvent.selectOptions(sheet.getByLabelText("Conta bancária (opcional)"), account);
    expect(sheet.getByLabelText("Descrição")).toHaveValue("Retirada para Pessoal Exemplo");
    await userEvent.dblClick(sheet.getByRole("button", { name: "Criar e parear" }));
    expect(await screen.findByText("Lançamento criado e pareado.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        method: "POST",
        path: "missing-sides",
        body: {
          action_id: expect.any(String),
          description: "Retirada para Pessoal Exemplo",
          entry: { book: "empresa", id: "b", version: 3 },
          side: { book: "pessoal", category: contribution, subcategory: null, account },
        },
      },
    ]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { level: 2 })).toHaveFocus());
  });

  it("asks for an expense when the company received the money", async () => {
    unpaired = [row("a", { entry: entry("a", { group: "contribution" }) })];
    open();
    await createFor("a");
    expect(await screen.findByText(/^Cria um gasto de/)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByLabelText("Categoria")).toHaveValue(company));
    expect(screen.getByLabelText("Descrição")).toHaveValue("Aporte de Pessoal Exemplo");
  });

  it("repeats the same action after a lost answer and shows that it already has a pair", async () => {
    open();
    await createFor("b");
    await waitFor(() => expect(screen.getByLabelText("Categoria")).toHaveValue(income));
    refusal = { status: 500, code: "internal", message: "x" };
    await press("Criar e parear");
    await screen.findByText(/^Não deu para confirmar se foi salvo/);
    refusal = { status: 409, code: "refused", message: "Este lançamento já tem par." };
    await press("Criar e parear");
    expect(await screen.findByText("Este lançamento já tem par.")).toBeInTheDocument();
    expect(sent).toHaveLength(2);
    expect(sent[1].body?.action_id).toBe(sent[0].body?.action_id);
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("keeps what is being typed when a pairing ends behind the sheet", async () => {
    const { promise, release } = hold();
    held = promise;
    open();
    await press(/^Parear com Lançamento p1/);
    await createFor("b");
    const description = await screen.findByLabelText("Descrição");
    await userEvent.clear(description);
    await userEvent.type(description, "Mesada");
    release();
    await screen.findByText("Lançamentos pareados.");
    await waitFor(() => expect(screen.queryByText("Lançamento a")).not.toBeInTheDocument());
    await delay(50);
    expect(description).toHaveValue("Mesada");
    expect(description).toHaveFocus();
  });
});
