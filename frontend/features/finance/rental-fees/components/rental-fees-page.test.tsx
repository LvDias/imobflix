import { QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import type { RentalFee, RentalFeeView } from "../api/rental-fees";
import { RentalFeesPage } from "./rental-fees-page";

type Schemas = components["schemas"];

vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro/taxas-de-aluguel",
  useSearchParams: () => new URLSearchParams(),
  useRouter: () => ({ push: vi.fn() }),
}));

const book = (id: string, name: string, kind: "business" | "personal" = "business"): Schemas["BookDto"] => ({
  id,
  name,
  kind,
  version: 1,
  member_ids: null,
});
const company = book("empresa", "Empresa Exemplo");
const branch = book("filial", "Filial Exemplo");

const fee = (id: string, more: Partial<RentalFee> = {}): RentalFee => ({
  id,
  status: "to_review",
  kind: "administration",
  property_code: `IM-${id}`,
  month: "2027-01",
  happened_on: "2027-02-10",
  amount: 25_000,
  ...more,
});
const inBook = { status: "confirmed", confirmed_amount: 25_000, book: { id: "empresa", name: "Empresa Exemplo" }, entry_on: "2027-02-10" } as const;
const name = (id: string) => `Taxa de administração, IM-${id} · janeiro de 2027`;

let books: Schemas["BookDto"][];
let permissions: string[];
let lists: Record<RentalFeeView, RentalFee[]>;
let sent: { path: string; body: Record<string, unknown> }[];
let answer: (path: string) => Response;

const refuse = (status: number, code: string, message = "Recusado", more: object = {}) =>
  HttpResponse.json({ error: { code, message, field: null, ...more } }, { status });
const saved = (more: Partial<RentalFee> = {}) => HttpResponse.json({ data: fee("a", { ...inBook, ...more }) });

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2027-02-22T15:00:00Z"), toFake: ["Date"] });
  toast.dismiss();
  books = [company];
  permissions = ["finance:access"];
  lists = { to_review: [fee("a"), fee("b", { kind: "brokerage", amount: 250_000 })], issues: [], confirmed: [], discarded: [] };
  sent = [];
  answer = () => saved();
  return () => vi.useRealTimers();
});

function open(search = "") {
  const send = async (request: Request, path: string) => {
    sent.push({ path, body: (await request.json()) as Record<string, unknown> });
    return answer(path);
  };
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({ data: { id: "ana", rental_fees_enabled: true, workspace: { id: "w", role: "owner", permissions } } }),
    ),
    http.get("*/api/finance/books", () => HttpResponse.json({ data: books })),
    http.get("*/api/finance/books/:id/catalog", ({ params }) =>
      HttpResponse.json({
        data: {
          accounts: params.id === "empresa" ? [{ id: "conta", name: "Conta Exemplo", version: 1 }] : [],
          cards: [],
          categories: [
            { id: `receita-${params.id}`, name: "Outras receitas", group: "income", version: 1 },
            { id: "marketing", name: "Marketing", group: "expense", version: 1 },
          ],
          subcategories: [],
          ids_with_entries: [],
        },
      }),
    ),
    http.get("*/api/finance/commissions", () =>
      HttpResponse.json({ data: [], meta: { page: 1, per_page: 1, total: 0 }, counts: { to_review: 0, issues: 0 } }),
    ),
    http.get("*/api/finance/rental-fees", ({ request }) => {
      const data = lists[new URL(request.url).searchParams.get("view") as RentalFeeView];
      return HttpResponse.json({
        data,
        meta: { page: 1, per_page: 20, total: data.length },
        counts: { to_review: lists.to_review.length, issues: lists.issues.length },
      });
    }),
    http.post("*/api/finance/rental-fees/:id/confirmation", ({ request, params }) => send(request, `${params.id}/confirmation`)),
    http.put("*/api/finance/rental-fees/:id/review", ({ request, params }) => send(request, `${params.id}/review`)),
  );
  render(
    <QueryClientProvider client={createQueryClient()}>
      <NuqsTestingAdapter searchParams={search} hasMemory>
        <RentalFeesPage />
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
}

const press = async (label: string | RegExp) => userEvent.click(await screen.findByRole("button", { name: label }));
const openSheet = async (id = "a") => {
  await press(`Confirmar: ${name(id)}`);
  const sheet = within(await screen.findByRole("dialog", { name: "Confirmar taxa" }));
  await sheet.findByLabelText("Categoria");
  return sheet;
};

describe("the lists", () => {
  it("shows only the fee, its rental by the code, and the counts", async () => {
    open();
    const card = (await screen.findByText("IM-a · janeiro de 2027")).closest("li")!;
    expect(card).toHaveTextContent("Taxa de administração");
    expect(card).toHaveTextContent("Recebida em 10/02/2027");
    expect(card).toHaveTextContent(/R\$\s250,00/);
    expect(screen.getByRole("heading", { name: "Comissão da locação" })).toBeInTheDocument();
    expect(screen.getByText(/O aluguel, que é do proprietário, nunca aparece aqui\.$/)).toBeInTheDocument();
    const picker = screen.getByRole("combobox", { name: "Mostrar" });
    await waitFor(() =>
      expect(within(picker).getAllByRole("option").map(({ textContent }) => textContent)).toEqual([
        "A revisar (2)",
        "Pendências (0)",
        "Confirmadas",
        "Descartadas",
      ]),
    );
  });

  it("says both amounts of what changed after the confirmation, and closes it with the amount that is seen", async () => {
    lists.issues = [
      fee("a", { ...inBook, status: "issue", confirmed_amount: 15_000, amount: 0, kind: null, property_code: null, month: null, happened_on: null }),
      fee("b", { ...inBook, status: "issue", confirmed_amount: 15_000, amount: 17_550 }),
    ];
    open("?ver=pendencias");
    const [removed, more] = (await screen.findAllByText("O valor mudou na locação")).map((text) => text.closest("li")!);
    expect(removed).toHaveTextContent("Taxa da locação");
    expect(removed).toHaveTextContent("Locação removida");
    expect(removed).toHaveTextContent(/Você confirmou R\$\s150,00 e agora é R\$\s0,00\. Diferença: −\sR\$\s150,00\./);
    expect(more).toHaveTextContent(/agora é R\$\s175,50\. Diferença: \+\sR\$\s25,50\./);
    expect(within(more).getByRole("link", { name: `Ver lançamentos: ${name("b")}` })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos?livro=empresa&ano=2027&mes=2",
    );
    await press(`Marcar como resolvida: ${name("b")}`);
    await press("Marcar como resolvida");
    expect(await screen.findByText("Pendência resolvida.")).toBeInTheDocument();
    expect(sent).toEqual([{ path: "b/review", body: { answer: "resolved", amount: 17_550 } }]);
  });

  it("tells a confirmed one from one that was already there", async () => {
    lists.confirmed = [fee("a", inBook), fee("b", { status: "confirmed", confirmed_amount: 25_000 })];
    open("?ver=confirmadas");
    expect(await screen.findByText("Livro: Empresa Exemplo")).toBeInTheDocument();
    expect(screen.getByText("Você disse que já estava no Financeiro.")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: /^Ver lançamentos/ })).toHaveLength(1);
  });

  it("restores what was discarded", async () => {
    lists.discarded = [fee("a", { status: "discarded" })];
    open("?ver=descartadas");
    await press(`Restaurar: ${name("a")}`);
    expect(await screen.findByText("Taxa de volta em A revisar.")).toBeInTheDocument();
    expect(sent).toEqual([{ path: "a/review", body: { answer: "to_review" } }]);
  });

  it("restores a confirmed one only while nothing of it is in the book", async () => {
    lists.confirmed = [
      fee("a", inBook),
      fee("b", { status: "confirmed", confirmed_amount: 25_000 }),
      fee("c", { ...inBook, entry_on: null }),
      fee("d", { status: "confirmed", confirmed_amount: 0, amount: 0 }),
    ];
    open("?ver=confirmadas");
    await screen.findByText("O lançamento foi excluído no livro.");
    const buttons = screen.getAllByRole("button", { name: /^Restaurar/ });
    expect(buttons.map((button) => button.getAttribute("aria-label"))).toEqual([`Restaurar: ${name("b")}`, `Restaurar: ${name("c")}`]);
    await press(`Restaurar: ${name("c")}`);
    expect(await screen.findByText("Taxa de volta em A revisar.")).toBeInTheDocument();
    expect(sent).toEqual([{ path: "c/review", body: { answer: "to_review" } }]);
  });

  it("shows the empty texts", async () => {
    lists.to_review = [];
    open();
    expect(await screen.findByText("Nenhuma taxa para revisar")).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Mostrar" }), "Confirmadas");
    expect(await screen.findByText("Nenhuma taxa confirmada.")).toBeInTheDocument();
  });
});

describe("who sees it", () => {
  it("asks who has only a personal book to talk to the owner", async () => {
    books = [book("pessoal", "Pessoal", "personal")];
    open();
    expect(await screen.findByText("Você precisa ter acesso a um livro da empresa para ver as taxas.")).toBeInTheDocument();
  });

  it("lets the owner without a company book create one before confirming", async () => {
    books = [];
    permissions.push("finance:manage");
    open();
    expect(await screen.findByRole("link", { name: "Criar livro" })).toHaveAttribute(
      "href",
      "/financeiro/ajustes?secao=livros&novo=taxas-de-aluguel",
    );
    expect(await screen.findByText("IM-a · janeiro de 2027")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Confirmar/ })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: `Descartar: ${name("a")}` })).toBeInTheDocument();
  });
});

describe("the answers", () => {
  it("confirms with the amount of the rental, the day of the record and only categories of income", async () => {
    open();
    const sheet = await openSheet();
    expect(sheet.queryByLabelText(/Valor/)).not.toBeInTheDocument();
    expect(sheet.queryByRole("option", { name: "Marketing" })).not.toBeInTheDocument();
    expect(sheet.getByText("Cria 1 receita efetivada no livro Empresa Exemplo.")).toBeInTheDocument();
    await press("Confirmar taxa");
    expect(await sheet.findByText("Escolha uma categoria.")).toBeInTheDocument();
    await userEvent.selectOptions(sheet.getByLabelText("Categoria"), "Outras receitas");
    await userEvent.selectOptions(sheet.getByLabelText("Conta (opcional)"), "Conta Exemplo");
    await press("Confirmar taxa");
    expect(await screen.findByText("Taxa confirmada.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        path: "a/confirmation",
        body: { book: "empresa", category: "receita-empresa", account: "conta", date: "2027-02-10", amount: 25_000 },
      },
    ]);
  });

  it("refuses a day that has not come", async () => {
    open();
    const sheet = await openSheet();
    await userEvent.selectOptions(sheet.getByLabelText("Categoria"), "Outras receitas");
    fireEvent.change(sheet.getByLabelText("Data"), { target: { value: "2027-02-23" } });
    await press("Confirmar taxa");
    expect(await sheet.findByText("Use hoje ou um dia que já passou.")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("leaves the category and the account of a book that was changed", async () => {
    books = [company, branch];
    open();
    const sheet = await openSheet();
    await userEvent.selectOptions(sheet.getByLabelText("Categoria"), "Outras receitas");
    await userEvent.selectOptions(sheet.getByLabelText("Conta (opcional)"), "Conta Exemplo");
    await userEvent.selectOptions(sheet.getByLabelText("Livro"), "filial");
    expect(await sheet.findByLabelText("Categoria")).toHaveValue("");
    expect(sheet.queryByLabelText("Conta (opcional)")).not.toBeInTheDocument();
    await userEvent.selectOptions(sheet.getByLabelText("Categoria"), "Outras receitas");
    await press("Confirmar taxa");
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toMatchObject({ book: "filial", category: "receita-filial", account: null });
  });

  const similar = () =>
    refuse(409, "similar_income", "Já existe uma receita deste valor.", {
      similar_income: { id: "pix", amount: 25_000, date: "2027-02-11", description: "Pix inventado", status: "settled", count: 1 },
    });

  it.each([
    ["it is the same money, and nothing is created", "É esta taxa", "a/review", { answer: "already_recorded", amount: 25_000 }, "Marcada como já lançada."],
    ["it is other money", "É outro dinheiro", "a/confirmation", { book: "empresa", similar_income_id: "pix" }, "Taxa confirmada."],
  ])("asks about a similar income: %s", async (_, button, path, body, done) => {
    answer = () => (sent.length === 1 ? similar() : path === "a/review" ? saved({ book: null, entry_on: null }) : saved());
    open();
    const sheet = await openSheet();
    await userEvent.selectOptions(sheet.getByLabelText("Categoria"), "Outras receitas");
    await press("Confirmar taxa");
    const question = await sheet.findByRole("group", { name: "Este dinheiro já está no livro?" });
    expect(question).toHaveTextContent("A taxa ainda não foi confirmada. Se for o mesmo dinheiro, ela contaria duas vezes.");
    await press(button);
    expect(await screen.findByText(done)).toBeInTheDocument();
    expect(sent).toHaveLength(2);
    expect(sent[1]).toMatchObject({ path, body });
  });

  it("names the book and says that the amount is another one, when the entry of a removed record is asked about", async () => {
    books = [company, branch];
    const similar_income = { id: "antiga", book_id: "filial", amount: 20_000, date: "2027-01-05", description: "Taxa", status: "settled", count: 1 };
    answer = () => refuse(409, "similar_income", "Já existe uma receita parecida.", { similar_income });
    open();
    const sheet = await openSheet();
    await userEvent.selectOptions(sheet.getByLabelText("Categoria"), "Outras receitas");
    await press("Confirmar taxa");
    const question = await sheet.findByRole("group", { name: "Este dinheiro já está no livro?" });
    expect(question).toHaveTextContent("O livro Filial Exemplo já tem uma receita parecida");
    expect(question).toHaveTextContent("O valor no livro é outro: se for esta taxa, corrija o lançamento depois.");
  });

  it("saves nothing when the amount changed in the rental", async () => {
    answer = () => refuse(409, "conflict");
    open();
    const sheet = await openSheet();
    await userEvent.selectOptions(sheet.getByLabelText("Categoria"), "Outras receitas");
    await press("Confirmar taxa");
    expect(await sheet.findByRole("button", { name: "Recarregar" })).toBeInTheDocument();
    expect(sent).toHaveLength(1);
  });

  it.each([
    ["Já está no Financeiro", "Você já lançou esta taxa?", "Já está no Financeiro", { answer: "already_recorded", amount: 25_000 }, "Marcada como já lançada."],
    ["Descartar", "Descartar a taxa?", "Descartar taxa", { answer: "discarded" }, "Taxa descartada."],
  ])("asks before %s", async (label, title, confirm, body, done) => {
    open();
    await press(`${label}: ${name("a")}`);
    const question = within(await screen.findByRole("alertdialog", { name: title }));
    expect(sent).toEqual([]);
    await userEvent.click(question.getByRole("button", { name: confirm }));
    expect(await screen.findByText(done)).toBeInTheDocument();
    expect(sent).toEqual([{ path: "a/review", body }]);
  });
});
