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
import { SettingsPage } from "./settings-page";

type Schemas = components["schemas"];

const replace = vi.hoisted(() => vi.fn());
vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro/ajustes",
  useSearchParams: () => new URLSearchParams(),
  useRouter: () => ({ replace }),
}));

const base = "*/api/finance/books";
const inBook = `${base}/empresa`;
const everything = ["finance:access", "finance:manage"];

let books: Schemas["BookDto"][];
let catalog: Schemas["CatalogDto"];
let balances: Schemas["OpeningBalanceDto"][];
let sent: { method: string; path: string; body: unknown }[];

const refuse = (status: number, code: string, message = "Recusado", field: string | null = null) =>
  HttpResponse.json({ error: { code, message, field } }, { status });

const removed = (path: string) => () => {
  sent.push({ method: "DELETE", path, body: null });
  return HttpResponse.json({ data: {} });
};

const record = (path: string, id = "novo") => async ({ request }: { request: Request }) => {
  const body = (await request.json()) as object;
  sent.push({ method: request.method, path, body });
  return HttpResponse.json({ data: { id, version: 1, ...body } }, { status: successOf(request) });
};

beforeEach(() => {
  vi.restoreAllMocks();
  replace.mockClear();
  sent = [];
  books = [
    { id: "empresa", name: "Empresa Exemplo", kind: "business", version: 3, member_ids: ["bia"] },
    { id: "pessoal", name: "Pessoal Exemplo", kind: "personal", version: 1, member_ids: [] },
  ];
  catalog = {
    accounts: [{ id: "conta", name: "Conta Exemplo", bank: "Banco Inventado", last_digits: "0042", version: 2 }],
    cards: [
      { id: "cartao", name: "Cartão Azul", limit: 500_000, closing_day: 5, due_day: 12, external_reference: "planilha-7", version: 4 },
    ],
    categories: [
      { id: "aluguel", name: "Aluguel", group: "expense", version: 1 },
      { id: "reserva", name: "Reserva", group: "investment", risk: "low", version: 1 },
    ],
    subcategories: [
      { id: "sala", name: "Sala comercial", category: "aluguel", version: 1 },
      { id: "geral", name: "Vale para tudo", category: null, version: 1 },
    ],
    ids_with_entries: ["aluguel", "cartao"],
  };
  balances = [
    { year: 2026, source: "carried", amount: { counted: -150_000, settled: -120_000 }, version: null },
    { year: 2025, source: "typed", amount: { counted: 80_000, settled: 80_000 }, version: 6 },
  ];
});

function open(search: string, permissions = everything) {
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({ data: { id: "ana", workspace: { id: "w", role: "owner", permissions } } }),
    ),
    http.get(base, () => HttpResponse.json({ data: books })),
    http.get(`${base}/:book/catalog`, () => HttpResponse.json({ data: catalog })),
    http.get(`${base}/:book/opening-balances`, () => HttpResponse.json({ data: balances })),
    http.get("*/api/finance/members", () =>
      HttpResponse.json({ data: [{ id: "bia", name: "Bia Exemplo" }, { id: "caio", name: "Caio Exemplo" }] }),
    ),
    http.get("*/api/members", () =>
      HttpResponse.json({
        data: [{ id: "bia", role: "finance" }, { id: "caio", role: "broker" }],
        meta: { page: 1, per_page: 100, total: 2 },
      }),
    ),
    http.get("*/api/finance/starting-categories", () =>
      HttpResponse.json({ data: [{ name: "Vendas diretas", group: "income" }, { name: "Marketing", group: "expense" }] }),
    ),
  );
  render(
    <QueryClientProvider client={createQueryClient()}>
      <NuqsTestingAdapter searchParams={search} hasMemory>
        <SettingsPage />
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
}

const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const sheet = (name: string) => screen.findByRole("dialog", { name });
const save = () => press("Salvar");
const type = async (label: string | RegExp, value: string) => {
  const field = await screen.findByLabelText(label);
  await userEvent.clear(field);
  if (value) await userEvent.type(field, value);
};

describe("SettingsPage", () => {
  it("lists the sections and carries the book and the period in the links", async () => {
    open("?livro=empresa&ano=2025");
    const list = screen.getByRole("navigation", { name: "Ajustes do financeiro" });
    expect(within(list).getAllByRole("link")).toHaveLength(5);
    expect(within(list).getByRole("link", { name: /^Cartões/ })).toHaveAttribute(
      "href",
      "/financeiro/ajustes?livro=empresa&ano=2025&secao=cartoes",
    );
  });

  it("tells who has no book to ask for one", async () => {
    books = [];
    open("?secao=livros&novo=1", ["finance:access"]);
    expect(await screen.findByText("Nenhum livro liberado para você")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("says when the settings cannot be loaded", async () => {
    open("?secao=contas&livro=empresa");
    server.use(http.get(`${inBook}/catalog`, () => refuse(403, "forbidden")));
    expect(await screen.findByText("Não foi possível carregar os ajustes.")).toBeInTheDocument();
  });

  it("shows an unknown book as not found, without saying why", async () => {
    open("?secao=contas&livro=outro");
    expect(await screen.findByText("Livro não encontrado")).toBeInTheDocument();
    await press("Ver meus livros");
    expect(await screen.findByRole("button", { name: "Conta Exemplo" })).toBeInTheDocument();
  });
});

describe("books", () => {
  it("shows only the books, without managing, to who is not the owner", async () => {
    books = [{ id: "empresa", name: "Empresa Exemplo", kind: "business", version: 3, member_ids: null }];
    open("?secao=livros&novo=1", ["finance:access"]);
    expect(await screen.findByText("Empresa (PJ)")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Gerenciar|Criar livro/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("creates the first book with the same action id after a lost answer", async () => {
    books = [];
    open("?secao=livros&novo=1");
    const bodies: Schemas["RegisterBookBody"][] = [];
    server.use(
      http.post(base, async ({ request }) => {
        bodies.push((await request.json()) as Schemas["RegisterBookBody"]);
        if (bodies.length === 1) return HttpResponse.error();
        return HttpResponse.json({ data: { id: "novo", name: "Empresa", kind: "business", version: 1 } }, { status: 201 });
      }),
    );
    expect(await sheet("Criar livro")).toHaveAccessibleDescription(
      "É onde você anota o que entra e o que sai. Você pode ter um da empresa e um pessoal.",
    );
    const submit = () => userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Criar livro" }));
    await submit();
    expect(await screen.findAllByText("Preencha este campo.")).toHaveLength(2);
    await userEvent.click(screen.getByRole("radio", { name: /^Pessoal \(PF\)/ }));
    expect(screen.getByLabelText("Nome do livro")).toHaveValue("Pessoal");
    await userEvent.click(screen.getByRole("radio", { name: /^Empresa \(PJ\)/ }));
    expect(screen.getByLabelText("Nome do livro")).toHaveValue("Empresa");
    await press("Categorias (2)");
    await userEvent.click(screen.getByRole("checkbox", { name: "Marketing" }));
    await submit();
    expect(await screen.findByText(/^Não deu para confirmar se foi salvo/)).toBeInTheDocument();
    await submit();
    await waitFor(() => expect(replace).toHaveBeenCalledWith("/financeiro?livro=novo"));
    expect(bodies[0]).toMatchObject({ kind: "business", name: "Empresa", left_out_categories: ["Marketing"] });
    expect(bodies[1]).toEqual(bodies[0]);
  });

  it("says what each kind of book is for, with none chosen", async () => {
    open("?secao=livros&novo=1");
    const dialog = await sheet("Criar livro");
    const [business, personal] = within(dialog).getAllByRole("radio");
    expect(business).toHaveAccessibleDescription(
      "Para o dinheiro do trabalho. As comissões dos seus negócios só entram aqui, mesmo que você trabalhe sem empresa aberta.",
    );
    expect(personal).toHaveAccessibleDescription("Para as contas da casa e da família.");
    expect(business).not.toBeChecked();
    expect(personal).not.toBeChecked();
    expect(within(dialog).getByText("Não dá para mudar o tipo depois.")).toBeInTheDocument();
  });

  it.each([
    ["the commissions back to them, with the kind already chosen", "comissoes", undefined, "Empresa", "/financeiro/comissoes?livro=novo"],
    ["the rental fees back to them", "taxas-de-aluguel", undefined, "Empresa", "/financeiro/taxas-de-aluguel?livro=novo"],
    ["the commissions to the book, when another kind is chosen", "comissoes", /^Pessoal \(PF\)/, "Pessoal", "/financeiro?livro=novo"],
  ])("takes who came from %s", async (_, from, other, name, address) => {
    open(`?secao=livros&novo=${from}`);
    const bodies: Schemas["RegisterBookBody"][] = [];
    server.use(
      http.post(base, async ({ request }) => {
        bodies.push((await request.json()) as Schemas["RegisterBookBody"]);
        return HttpResponse.json({ data: { id: "novo" } }, { status: 201 });
      }),
    );
    const dialog = await sheet("Criar livro");
    expect(within(dialog).getByRole("radio", { name: /^Empresa \(PJ\)/ })).toBeChecked();
    if (other) await userEvent.click(within(dialog).getByRole("radio", { name: other }));
    expect(within(dialog).getByLabelText("Nome do livro")).toHaveValue(name);
    await userEvent.click(within(dialog).getByRole("button", { name: "Criar livro" }));
    await waitFor(() => expect(replace).toHaveBeenLastCalledWith(address));
    expect(bodies).toMatchObject([{ kind: other ? "personal" : "business", name, left_out_categories: [] }]);
  });

  it("asks for another book when the content changes after a lost answer", async () => {
    open("?secao=livros&novo=1");
    const bodies: Schemas["RegisterBookBody"][] = [];
    server.use(
      http.post(base, async ({ request }) => {
        bodies.push((await request.json()) as Schemas["RegisterBookBody"]);
        return HttpResponse.error();
      }),
    );
    const dialog = await sheet("Criar livro");
    const submit = () => userEvent.click(within(dialog).getByRole("button", { name: "Criar livro" }));
    for (const kind of [/^Empresa \(PJ\)/, /^Pessoal \(PF\)/, /^Empresa \(PJ\)/]) {
      const sentBefore = bodies.length;
      await userEvent.click(within(dialog).getByRole("radio", { name: kind }));
      await submit();
      await waitFor(() => expect(bodies).toHaveLength(sentBefore + 1));
      await within(dialog).findByText(/^Não deu para confirmar se foi salvo/);
    }
    expect(bodies[1].action_id).not.toBe(bodies[0].action_id);
    expect(bodies[2]).toEqual(bodies[0]);
  });

  it("shows a refused suggestion and sends only the ones that still exist", async () => {
    open("?secao=livros&novo=1");
    const bodies: Schemas["RegisterBookBody"][] = [];
    const problem = "Uma das categorias não existe mais.";
    server.use(
      http.post(base, async ({ request }) => {
        bodies.push((await request.json()) as Schemas["RegisterBookBody"]);
        if (bodies.length > 1) return HttpResponse.json({ data: { id: "novo" } }, { status: 201 });
        server.use(
          http.get("*/api/finance/starting-categories", () =>
            HttpResponse.json({ data: [{ name: "Vendas diretas", group: "income" }] }),
          ),
        );
        return refuse(422, "validation_error", problem, "left_out_categories");
      }),
    );
    const dialog = await sheet("Criar livro");
    const submit = () => userEvent.click(within(dialog).getByRole("button", { name: "Criar livro" }));
    await userEvent.click(within(dialog).getByRole("radio", { name: /^Empresa \(PJ\)/ }));
    await press("Categorias (2)");
    await userEvent.click(screen.getByRole("checkbox", { name: "Marketing" }));
    await submit();
    expect(await screen.findByText(problem)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("checkbox", { name: "Marketing" })).not.toBeInTheDocument());
    await submit();
    await waitFor(() => expect(replace).toHaveBeenCalledWith("/financeiro?livro=novo"));
    expect(bodies.map((body) => body.left_out_categories)).toEqual([["Marketing"], []]);
  });

  it("saves name and access together and warns about a personal book", async () => {
    open("?secao=livros");
    server.use(http.put(`${base}/pessoal`, record("pessoal")));
    expect(await screen.findByText("Empresa (PJ) · Você e mais 1 pessoa")).toBeInTheDocument();
    expect(screen.getByText("Pessoal (PF) · Só você")).toBeInTheDocument();
    await press("Gerenciar Pessoal Exemplo");
    await sheet("Pessoal Exemplo");
    await userEvent.click(await screen.findByRole("checkbox", { name: "Caio Exemplo · Corretor" }));
    expect(screen.getByText(/Este é um livro pessoal/)).toBeInTheDocument();
    await save();
    expect(await screen.findByText("Livro atualizado.")).toBeInTheDocument();
    expect(sent[0].body).toEqual({ name: "Pessoal Exemplo", member_ids: ["caio"], version: 1 });
    await waitFor(() => expect(screen.getByRole("button", { name: "Gerenciar Pessoal Exemplo" })).toHaveFocus());
  });

  it("keeps a book with records and says why", async () => {
    open("?secao=livros");
    const reason = "Este livro já tem registros e não pode ser excluído.";
    server.use(http.delete(inBook, () => refuse(409, "refused", reason)));
    await press("Gerenciar Empresa Exemplo");
    await press("Excluir livro");
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Excluir livro" }));
    expect(await screen.findByText(reason)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Recarregar" })).not.toBeInTheDocument();
  });
});

it.each([
  ["livros", "Gerenciar Empresa Exemplo", "Empresa Exemplo", "Livro"],
  ["contas", "Conta Exemplo", "Conta Exemplo", "Conta bancária"],
  ["cartoes", "Cartão Azul", "Cartão Azul", "Cartão"],
  ["categorias", "Aluguel", "Aluguel", "Categoria"],
  ["categorias", "Sala comercial", "Sala comercial", "Subcategoria"],
])("keeps the written name out of the notice of a lost answer: %s, %s", async (section, button, title, name) => {
  const fail = () => refuse(500, "internal");
  server.use(http.put(`${base}*`, fail), http.patch(`${base}*`, fail));
  open(`?livro=empresa&secao=${section}`);
  await press(button);
  const dialog = await sheet(title);
  await userEvent.type(within(dialog).getAllByRole("textbox")[0], " de Fulano");
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  await within(dialog).findByRole("alert");
  expect(dialog.querySelector("[data-unconfirmed]")).toHaveAttribute(
    "data-unconfirmed",
    `O envio de “${name}” pode ter sido salvo. Confira antes de repetir.`,
  );
});

describe("accounts and cards", () => {
  it("never sends a full account number and points at a repeated name", async () => {
    open("?secao=contas&livro=empresa");
    server.use(
      http.post(`${inBook}/accounts`, () =>
        refuse(422, "validation_error", "Já existe uma conta bancária com este nome.", "name"),
      ),
    );
    await press("Nova conta bancária");
    await type("Nome da conta bancária", "Conta Exemplo");
    await type("Últimos 4 dígitos (opcional)", "123456");
    await save();
    expect(await screen.findByText("Informe só os 4 últimos dígitos.")).toBeInTheDocument();
    await type("Últimos 4 dígitos (opcional)", "");
    await save();
    expect(await screen.findByText("Já existe uma conta bancária com este nome.")).toBeInTheDocument();
    expect(screen.getByLabelText("Nome da conta bancária")).toHaveFocus();
  });

  it("removes an account and moves the focus to the heading", async () => {
    open("?secao=contas&livro=empresa");
    server.use(
      http.delete(`${inBook}/accounts/conta`, () => {
        catalog = { ...catalog, accounts: [] };
        return removed("conta")();
      }),
    );
    await press("Conta Exemplo");
    await press("Excluir");
    const dialog = await screen.findByRole("alertdialog", { name: "Excluir Conta Exemplo?" });
    expect(within(dialog).getByText("Ela sai das listas.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Excluir" }));
    expect(await screen.findByText("Conta bancária excluída.")).toBeInTheDocument();
    expect(await screen.findByText("Nenhuma conta bancária")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Contas bancárias" })).toHaveFocus());
  });

  it("keeps the external reference of a card and warns that old entries keep its name", async () => {
    open("?secao=cartoes&livro=empresa");
    server.use(http.put(`${inBook}/cards/cartao`, record("cartao")));
    expect(await screen.findByText("Limite de R$ 5.000,00 · Fecha dia 5 · Vence dia 12")).toBeInTheDocument();
    await press("Cartão Azul");
    expect(screen.getByText("Referência externa: planilha-7")).toBeInTheDocument();
    await press("Excluir");
    expect(await screen.findByText(/não dá mais para ver as faturas dele nem corrigir valor ou data das compras já pagas/)).toBeInTheDocument();
    await press("Cancelar");
    await type("Dia do fechamento", "32");
    await save();
    expect(await screen.findByText("Informe um dia de 1 a 31.")).toBeInTheDocument();
    await type("Dia do fechamento", "8");
    await save();
    expect(await screen.findByText("Cartão salvo.")).toBeInTheDocument();
    expect(sent[0].body).toEqual({
      name: "Cartão Azul",
      limit: 500_000,
      closing_day: 8,
      due_day: 12,
      last_digits: null,
      external_reference: "planilha-7",
      version: 4,
    });
  });

  it("sends the version that was opened, even if the list changes behind the sheet", async () => {
    open("?secao=contas&livro=empresa");
    server.use(
      http.put(`${inBook}/accounts/conta`, async ({ request }) => {
        sent.push({ method: "PUT", path: "conta", body: await request.json() });
        return refuse(409, "conflict");
      }),
    );
    await press("Conta Exemplo");
    await sheet("Conta Exemplo");
    catalog = { ...catalog, accounts: [{ ...catalog.accounts[0], bank: "Outro Banco", version: 9 }] };
    window.dispatchEvent(new Event("visibilitychange"));
    await screen.findByText("Outro Banco · Final 0042");
    await type("Nome da conta bancária", "Conta Nova");
    await save();
    expect(await screen.findByText(/alterados em outro lugar/)).toBeInTheDocument();
    expect(sent[0].body).toMatchObject({ version: 2 });
    await press("Recarregar");
    expect(await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" })).toBeVisible();
    await press("Continuar editando");
    expect(await screen.findByLabelText("Nome da conta bancária")).toHaveValue("Conta Nova");
    await waitFor(() => expect(screen.getByRole("button", { name: "Recarregar" })).toHaveFocus());
    await press("Recarregar");
    await press("Descartar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it.each([
    ["save", "refused", "Recusado ao salvar."],
    ["remove", "refused", "Recusado ao excluir."],
    ["save", "conflict", /Sua alteração não foi salva/],
    ["remove", "conflict", /Nada foi excluído/],
  ])("tells why it failed after the sheet was closed (%s, %s)", async (action, code, told) => {
    open("?secao=cartoes&livro=empresa");
    let answer = () => {};
    const answered = new Promise<void>((resolve) => (answer = resolve));
    const handler = async () => {
      sent.push({ method: action, path: "cartao", body: null });
      await answered;
      return refuse(409, code, `Recusado ao ${action === "save" ? "salvar" : "excluir"}.`);
    };
    server.use(http.put(`${inBook}/cards/cartao`, handler), http.delete(`${inBook}/cards/cartao`, handler));
    await press("Cartão Azul");
    if (action === "save") await save();
    else {
      await press("Excluir");
      await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Excluir" }));
    }
    await waitFor(() => expect(sent).toHaveLength(1));
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    answer();
    expect(await screen.findByText(told)).toBeInTheDocument();
  });

  it("sends once when submitted twice in the same instant", async () => {
    open("?secao=contas&livro=empresa");
    const put = record("conta");
    server.use(
      http.put(`${inBook}/accounts/conta`, async (info) => {
        const response = await put(info);
        await delay(50);
        return response;
      }),
    );
    await press("Conta Exemplo");
    const form = (await screen.findByLabelText("Nome da conta bancária")).closest("form")!;
    fireEvent.submit(form);
    fireEvent.submit(form);
    await screen.findByText("Conta bancária salva.");
    expect(sent).toHaveLength(1);
  });

  it("says that a record is gone and reloads the list", async () => {
    open("?secao=contas&livro=empresa");
    server.use(
      http.put(`${inBook}/accounts/conta`, () => {
        catalog = { ...catalog, accounts: [] };
        return refuse(404, "not_found");
      }),
    );
    expect(await screen.findByRole("link", { name: "Importar extrato" })).toHaveAttribute(
      "href",
      expect.stringMatching(/^\/financeiro\/importar\?livro=empresa/),
    );
    await press("Conta Exemplo");
    await save();
    expect(await screen.findByText("Não encontramos este registro. Ele pode já ter sido removido ou ter saído da sua lista.")).toBeInTheDocument();
    expect(await screen.findByText("Nenhuma conta bancária")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Importar extrato" })).not.toBeInTheDocument();
  });
});

describe("categories", () => {
  it("asks for the risk only where it exists and sends it", async () => {
    open("?secao=categorias&livro=empresa");
    server.use(http.post(`${inBook}/categories`, record("categorias")));
    await press("Nova categoria");
    await type("Nome", "Resgate da reserva");
    await userEvent.selectOptions(screen.getByLabelText("Grupo"), "Gasto");
    expect(screen.queryByLabelText("Risco")).not.toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("Grupo"), "Resgate");
    expect(screen.getByText(/O resgate diminui o total desse risco/)).toBeInTheDocument();
    await save();
    expect(await screen.findByText("Preencha este campo.")).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("Risco"), "Baixo");
    await save();
    expect(await screen.findByText("Categoria salva.")).toBeInTheDocument();
    expect(sent[0].body).toEqual({ name: "Resgate da reserva", group: "redemption", risk: "low" });
  });

  it("fixes the group of a category in use and sends it back unchanged", async () => {
    open("?secao=categorias&livro=empresa");
    server.use(http.put(`${inBook}/categories/aluguel`, record("aluguel")));
    await press("Aluguel");
    expect(await screen.findByText(/Esta categoria tem lançamentos/)).toBeInTheDocument();
    expect(screen.queryByLabelText("Grupo")).not.toBeInTheDocument();
    await type("Nome", "Aluguéis");
    await save();
    await screen.findByText("Categoria salva.");
    expect(sent[0].body).toMatchObject({ name: "Aluguéis", group: "expense", risk: null, version: 1 });
  });

  it("starts with only Gasto open on the phone and shows where each subcategory belongs", async () => {
    vi.spyOn(window, "matchMedia").mockImplementation(
      () => Object.assign(new EventTarget(), { matches: false }) as unknown as MediaQueryList,
    );
    open("?secao=categorias&livro=empresa");
    expect(await screen.findByRole("button", { name: "Gasto (1)" })).toHaveAttribute("aria-expanded", "true");
    expect(
      within(screen.getByRole("list", { name: "Subcategorias de Aluguel" })).getByText("Sala comercial"),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Reserva" })).not.toBeInTheDocument();
    await press("Investimento (1)");
    expect(screen.getByRole("button", { name: "Reserva" })).toBeInTheDocument();
    expect(screen.getByText("Risco baixo")).toBeInTheDocument();
  });

  it("opens a closed group on the phone when a category enters it", async () => {
    vi.spyOn(window, "matchMedia").mockImplementation(
      () => Object.assign(new EventTarget(), { matches: false }) as unknown as MediaQueryList,
    );
    open("?secao=categorias&livro=empresa");
    server.use(
      http.post(`${inBook}/categories`, () => {
        const created = { id: "acoes", name: "Ações", group: "investment", risk: "high", version: 1 } as const;
        catalog = { ...catalog, categories: [...catalog.categories, created] };
        return HttpResponse.json({ data: created }, { status: 201 });
      }),
    );
    expect(await screen.findByRole("button", { name: "Investimento (1)" })).toHaveAttribute("aria-expanded", "false");
    await press("Nova categoria");
    await type("Nome", "Ações");
    await userEvent.selectOptions(screen.getByLabelText("Grupo"), "Investimento");
    await userEvent.selectOptions(screen.getByLabelText("Risco"), "Alto");
    await save();
    expect(await screen.findByRole("button", { name: "Ações" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Investimento (2)" })).toHaveAttribute("aria-expanded", "true");
  });

  it("creates a subcategory for every category", async () => {
    open("?secao=categorias&livro=empresa");
    server.use(http.post(`${inBook}/subcategories`, record("subcategorias")));
    await press("Nova subcategoria");
    await type("Nome", "Extra");
    await userEvent.selectOptions(screen.getByLabelText("Categoria"), "Todas as categorias");
    await save();
    await screen.findByText("Subcategoria salva.");
    expect(sent[0].body).toEqual({ name: "Extra", category: null });
  });
});

describe("opening balance", () => {
  it("says which balance is in use and types a negative one", async () => {
    open("?secao=saldo-inicial&livro=empresa");
    server.use(http.put(`${inBook}/opening-balances/2026`, record("2026")));
    expect(await screen.findByText("Veio do saldo de dezembro de 2025")).toBeInTheDocument();
    expect(screen.getByText("Informado por você")).toBeInTheDocument();
    await press("Alterar saldo inicial de 2026");
    expect(screen.getByRole("radio", { name: "Negativo" })).toBeChecked();
    expect(screen.queryByRole("button", { name: "Voltar ao calculado" })).not.toBeInTheDocument();
    await type("Valor em reais", "-10");
    await save();
    expect(await screen.findByText("Informe o valor sem o sinal e escolha Negativo.")).toBeInTheDocument();
    await type("Valor em reais", "2.500,10");
    await save();
    await screen.findByText("Saldo inicial salvo.");
    expect(sent[0].body).toEqual({ amount: -250_010, version: null });
  });

  it("accepts zero, but not a year already typed", async () => {
    open("?secao=saldo-inicial&livro=empresa");
    server.use(http.put(`${inBook}/opening-balances/2024`, record("2024")));
    await press("Informar saldo de outro ano");
    await type("Ano", "2025");
    await type("Valor em reais", "0");
    await save();
    expect(await screen.findByText(/O saldo deste ano já foi informado/)).toBeInTheDocument();
    await type("Ano", "2024");
    await save();
    await screen.findByText("Saldo inicial salvo.");
    expect(sent[0].body).toEqual({ amount: 0, version: null });
  });

  it("goes back to the calculated balance with the version on the screen", async () => {
    open("?secao=saldo-inicial&livro=empresa");
    server.use(
      http.delete(`${inBook}/opening-balances/2025`, ({ request }) =>
        removed(new URL(request.url).search)(),
      ),
    );
    await press("Alterar saldo inicial de 2025");
    await press("Voltar ao calculado");
    await userEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Voltar ao calculado" }),
    );
    await screen.findByText("Agora vale o saldo calculado.");
    expect(sent[0].path).toBe("?version=6");
  });
});
