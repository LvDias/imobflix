import { QueryClientProvider, useQuery, type QueryClient } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { ApiError } from "@/lib/api/client";
import { server } from "@/test/server";
import { booksKey, financeKey, type Book } from "../api/use-books";
import { FinanceBlock, keepWithinBook } from "./finance-block";
import { FinancePage } from "./finance-page";

vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro/lancamentos",
  useSearchParams: () => new URLSearchParams(),
}));

const company: Book = { id: "empresa", name: "Empresa Exemplo", kind: "business", version: 1 };
const personal: Book = { id: "pessoal", name: "Pessoal", kind: "personal", version: 1 };

let client: QueryClient;
let answer: (key: string) => Promise<string>;
let second: string | undefined;
const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  client = createQueryClient();
  answer = async (key) => `Resultado ${key}`;
  second = undefined;
  onUrlUpdate.mockClear();
  return () => vi.useRealTimers();
});

function Content({ book, month, name = "sample" }: { book: Book; month: number; name?: string }) {
  const query = useQuery({
    queryKey: [...financeKey(book.id), name, month],
    queryFn: () => answer(name === "sample" ? `${book.id} ${month}` : name),
    placeholderData: keepWithinBook(book.id),
    retry: false,
  });
  return (
    <FinanceBlock query={query} errorText="Não foi possível carregar o resumo." skeleton={<p>Esqueleto</p>}>
      {(text) => <p>{text}</p>}
    </FinanceBlock>
  );
}

function open(books: Book[] | undefined, search = "", permissions = ["finance:access"]) {
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({ data: { id: "ana", workspace: { id: "conta", role: "broker", permissions } } }),
    ),
  );
  server.use(http.get("*/api/finance/books", () => (books ? HttpResponse.json({ data: books }) : new Promise<never>(() => {}))));
  if (books) client.setQueryData(booksKey, books);
  render(
    <QueryClientProvider client={client}>
      <NuqsTestingAdapter searchParams={search} onUrlUpdate={onUrlUpdate} hasMemory>
        <FinancePage title="Lançamentos" period="month-or-year" skeleton={<p>Esqueleto</p>}>
          {({ book, period }) => (
            <>
              <Content book={book} month={period.month} />
              {second && <Content book={book} month={period.month} name={second} />}
            </>
          )}
        </FinancePage>
      </NuqsTestingAdapter>
    </QueryClientProvider>,
  );
}

const address = () => onUrlUpdate.mock.lastCall?.[0];

describe("FinancePage", () => {
  it("shows header, period and navigation while the books load", async () => {
    open(undefined);
    expect(screen.getByRole("heading", { level: 1, name: "Lançamentos" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Mês" })).toHaveValue("12");
    expect(screen.getByRole("navigation", { name: "Financeiro" })).toBeInTheDocument();
    expect((await screen.findByText("Esqueleto")).closest("[aria-busy=true]")).not.toBeNull();
  });

  it("shows the error state when the books fail", async () => {
    open(undefined);
    server.use(http.get("*/api/finance/books", () => new HttpResponse(null, { status: 403 })));
    await act(() => client.resetQueries({ queryKey: booksKey }));
    expect(await screen.findByText("Não foi possível carregar os seus livros.")).toBeInTheDocument();
  });

  it("opens the first book and completes the address without a new history entry", async () => {
    open([company, personal]);
    expect(await screen.findByText("Resultado empresa 12")).toBeInTheDocument();
    await waitFor(() => expect(address()?.queryString).toBe("?livro=empresa"));
    expect(address()?.options.history).toBe("replace");
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("drops the filters of the old book and announces the new one once its data arrives", async () => {
    let arrive = () => {};
    answer = (key) => (key.startsWith("pessoal") ? new Promise((resolve) => (arrive = () => resolve(key))) : Promise.resolve(key));
    open([company, personal], "?livro=empresa&mes=11&categoria=c1&origem=o1&lancamento=l1&pagina=3&busca=luz");
    expect(await screen.findByText("empresa 11")).toBeInTheDocument();
    const picker = screen.getByRole("combobox", { name: "Livro" });
    await userEvent.selectOptions(picker, "Pessoal · Pessoal (PF)");
    expect(address()?.queryString).toBe("?livro=pessoal&mes=11&busca=luz");
    expect(address()?.options.history).toBe("push");
    expect(picker).toHaveFocus();
    expect(screen.queryByText("empresa 11")).not.toBeInTheDocument();
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
    act(() => arrive());
    await waitFor(() =>
      expect(screen.getByRole("status")).toHaveTextContent("Mostrando novembro de 2026, livro Pessoal."),
    );
  });

  it("dims the old month until the new one arrives and never leaves it under an error", async () => {
    let fail = () => {};
    answer = (key) => (key.endsWith("11") ? new Promise((_, reject) => (fail = () => reject(new Error("x")))) : Promise.resolve(key));
    open([company], "?livro=empresa");
    await screen.findByText("empresa 12");
    await userEvent.click(screen.getByRole("button", { name: "Mês anterior" }));
    expect(address()?.queryString).toBe("?livro=empresa&ano=2026&mes=11");
    expect(screen.getByText("empresa 12").closest("[aria-busy=true]")).toHaveClass("opacity-60");
    act(() => fail());
    expect(await screen.findByText("Não foi possível carregar o resumo.")).toBeInTheDocument();
    expect(screen.queryByText("empresa 12")).not.toBeInTheDocument();
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("fixes an invalid period in the address", async () => {
    open([company], "?livro=empresa&ano=2025&mes=13");
    expect(await screen.findByText("Resultado empresa 12")).toBeInTheDocument();
    await waitFor(() => expect(address()?.queryString).toBe("?livro=empresa&ano=2025"));
    expect(address()?.options.history).toBe("replace");
  });

  it("shows a single book as text", async () => {
    open([company], "?livro=empresa");
    expect(await screen.findByText("Empresa Exemplo · Empresa (PJ)")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Livro" })).not.toBeInTheDocument();
  });

  it("does not say whether an unknown book exists and goes back to the person's own", async () => {
    open([company], "?livro=outro&ano=2025");
    expect(await screen.findByText("Livro não encontrado")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ver meus livros" }));
    expect(await screen.findByText("Resultado empresa 12")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toHaveFocus();
    expect(screen.getByRole("combobox", { name: "Ano" })).toHaveValue("2025");
  });

  it("removes what was on screen when the book answers 404", async () => {
    open([company], "?livro=empresa");
    await screen.findByText("Resultado empresa 12");
    answer = () => Promise.reject(new ApiError(new Response(null, { status: 404 })));
    await act(() => client.refetchQueries({ queryKey: financeKey("empresa") }));
    expect(await screen.findByText("Livro não encontrado")).toBeInTheDocument();
    expect(screen.queryByText("Resultado empresa 12")).not.toBeInTheDocument();
  });

  it("says once that the book is gone and lets the person try again", async () => {
    second = "cards";
    answer = () => Promise.reject(new ApiError(new Response(null, { status: 404 })));
    open([company], "?livro=empresa");
    expect(await screen.findAllByText("Livro não encontrado")).toHaveLength(1);
    expect(screen.queryByRole("navigation")).not.toBeInTheDocument();
    answer = async (key) => key;
    await userEvent.click(screen.getByRole("button", { name: "Ver meus livros" }));
    expect(await screen.findByText("empresa 12")).toBeInTheDocument();
  });

  it("forgets the answers of a lost book, so an old refusal does not come back", async () => {
    open([company], "?livro=empresa");
    await screen.findByText("Resultado empresa 12");
    answer = () => Promise.reject(new ApiError(new Response(null, { status: 404 })));
    await act(() => client.refetchQueries({ queryKey: financeKey("empresa") }));
    await screen.findByText("Livro não encontrado");
    answer = async () => "De volta";
    await userEvent.click(screen.getByRole("button", { name: "Ver meus livros" }));
    expect(await screen.findByText("De volta")).toBeInTheDocument();
    expect(screen.queryByText("Livro não encontrado")).not.toBeInTheDocument();
  });

  it("still announces the new month when only one part of the page fails", async () => {
    second = "cards";
    answer = (key) => (key === "cards" ? Promise.reject(new Error("x")) : Promise.resolve(key));
    open([company], "?livro=empresa");
    await screen.findByText("empresa 12");
    await userEvent.click(screen.getByRole("button", { name: "Mês anterior" }));
    await waitFor(() =>
      expect(screen.getByRole("status")).toHaveTextContent("Mostrando novembro de 2026, livro Empresa Exemplo."),
    );
  });

  it("tells a member without books to ask, and lets the owner create one", async () => {
    open([]);
    expect(await screen.findByText("Nenhum livro liberado para você")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Financeiro" })).toBeInTheDocument();
    expect(screen.queryByRole("navigation")).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Criar livro" })).not.toBeInTheDocument();
  });

  it("offers the owner to create the first book", async () => {
    open([], "", ["finance:access", "finance:manage"]);
    expect(await screen.findByRole("link", { name: "Criar livro" })).toHaveAttribute(
      "href",
      "/financeiro/ajustes?secao=livros&novo=1",
    );
  });
});

describe("FinanceNav", () => {
  const rest = async () => {
    await userEvent.click(screen.getByRole("button", { name: "Mais em Financeiro" }));
    return within(await screen.findByRole("dialog"))
      .getAllByRole("link")
      .map((link) => link.textContent);
  };

  it("carries book and period and counts only what there is to see", async () => {
    server.use(
      http.get("*/api/finance/charge-notices", () =>
        HttpResponse.json({
          data: [],
          meta: { page: 1, per_page: 5, total: 4 },
          books: [
            { book: { id: "pessoal", name: "Pessoal" }, count: 1 },
            { book: { id: "empresa", name: "Empresa Exemplo" }, count: 3 },
          ],
        }),
      ),
    );
    open([company], "?livro=empresa&ano=2025&mes=2&categoria=c1");
    await screen.findByText("Resultado empresa 2");
    expect(await screen.findByRole("link", { name: "Cobranças, 3 para ver" })).toHaveAttribute(
      "href",
      "/financeiro/avisos?livro=empresa&ano=2025&mes=2",
    );
    expect(screen.getByRole("link", { name: "Lançamentos" })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("link", { name: "Resumo" })).not.toHaveAttribute("aria-current");
    expect(await rest()).toContain("Comissões");
  });

  it("hides Conciliação and Comissões from who sees no company book", async () => {
    open([personal], "?livro=pessoal");
    await screen.findByText("Resultado pessoal 12");
    const names = await rest();
    expect(names).not.toContain("Conciliação");
    expect(names).not.toContain("Comissões");
  });

  it("keeps Comissões for the owner, whose commissions wait for a company book", async () => {
    open([personal], "?livro=pessoal", ["finance:access", "finance:manage"]);
    await screen.findByText("Resultado pessoal 12");
    await waitFor(() => expect(client.getQueryData(["current-user"])).toBeDefined());
    expect(await rest()).toContain("Comissões");
  });

  it("shows Taxas de aluguel with what waits, only with the reviews on", async () => {
    server.use(
      http.get("*/api/finance/rental-fees", () =>
        HttpResponse.json({ data: [], meta: { page: 1, per_page: 1, total: 2 }, counts: { to_review: 2, issues: 1 } }),
      ),
    );
    open([company], "?livro=empresa");
    await screen.findByText("Resultado empresa 12");
    await waitFor(() => expect(client.getQueryData(["current-user"])).toBeDefined());
    const off = await rest();
    expect(off.join()).not.toContain("Taxas de aluguel");
    act(() => void client.setQueryData<object>(["current-user"], (user) => user && { ...user, rental_fees_enabled: true }));
    expect(await screen.findByRole("link", { name: /^Taxas de aluguel, 3 / })).toBeInTheDocument();
  });
});
