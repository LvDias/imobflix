import { QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { heldRequest } from "@/test/late-failure";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { server } from "@/test/server";
import type { Commission, CommissionView } from "../api/commissions";
import { CommissionsPage } from "./commissions-page";

type Schemas = components["schemas"];

const push = vi.fn();
vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro/comissoes",
  useSearchParams: () => new URLSearchParams(),
  useRouter: () => ({ push }),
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
const personal = book("pessoal", "Pessoal Exemplo", "personal");

const commission = (id: string, more: Partial<Commission> = {}): Commission => ({
  id,
  version: 1,
  status: "to_review",
  deal: { id: `negocio-${id}`, property_title: `Casa ${id}`, buyer_name: "Cliente Exemplo", can_open: true },
  closed_on: "2026-12-20",
  sale_value: 35_000_000,
  fee: 800_000,
  fee_percentage: "2.6000",
  entries: { settled_count: 0, pending_count: 0, received: 0, pending: 0 },
  has_other_issue: false,
  ...more,
});
const name = (id: string) => `Casa ${id} · Cliente Exemplo`;

let books: Schemas["BookDto"][];
let permissions: string[];
let lists: Record<CommissionView, Commission[]>;
let total: number | undefined;
let accounts: Schemas["AccountDto"][];
let catalogHeld: Promise<void> | undefined;
let sent: { path: string; body: Record<string, unknown> | null }[];
let answer: (path: string) => Response | Promise<Response>;

const refuse = (status: number, code: string, message = "Recusado", field: string | null = null) =>
  HttpResponse.json({ error: { code, message, field } }, { status });
const saved = (more: Partial<Commission> = {}) =>
  HttpResponse.json({
    data: commission("a", {
      status: "confirmed",
      amount: 800_000,
      book: { id: "empresa", name: "Empresa Exemplo" },
      entries: { settled_count: 0, pending_count: 1, received: 0, pending: 800_000 },
      ...more,
    }),
  });

const inTwoParts = { entries: { settled_count: 0, pending_count: 2, received: 0, pending: 790_000 } };

function showAt(width: number) {
  vi.spyOn(window, "matchMedia").mockImplementation(
    (query) =>
      Object.assign(new EventTarget(), {
        matches: width >= Number(/min-width: (\d+)px/.exec(query)?.[1] ?? Infinity),
      }) as unknown as MediaQueryList,
  );
}

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  showAt(360);
  push.mockClear();
  toast.dismiss();
  books = [company, personal];
  permissions = ["finance:access", "customer:read"];
  lists = { to_review: [commission("a"), commission("b")], issues: [], confirmed: [], closed: [] };
  total = undefined;
  accounts = [];
  sent = [];
  catalogHeld = undefined;
  answer = () => saved();
  return () => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  };
});

function open(search = "") {
  const client = createQueryClient();
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({ data: { id: "ana", workspace: { id: "w", role: "owner", permissions } } }),
    ),
    http.get("*/api/finance/books", () => HttpResponse.json({ data: books })),
    http.get("*/api/finance/books/:id/catalog", async ({ params }) => {
      await catalogHeld;
      return HttpResponse.json({
        data: {
          accounts,
          cards: [],
          categories: [
            { id: `outras-${params.id}`, name: "Outras receitas", group: "income", version: 1 },
            ...(params.id === "empresa" ? [{ id: "diretas", name: "Vendas diretas", group: "income", version: 1 }] : []),
            { id: "marketing", name: "Marketing", group: "expense", version: 1 },
            { id: "pessoas", name: "Pessoas", group: "expense", version: 1 },
          ],
          subcategories: [],
          ids_with_entries: [],
        },
      });
    }),
    http.get("*/api/finance/commissions", ({ request }) => {
      const { searchParams } = new URL(request.url);
      const data = lists[searchParams.get("view") as CommissionView];
      return HttpResponse.json({
        data,
        meta: { page: Number(searchParams.get("page") ?? 1), per_page: 20, total: total ?? data.length },
        counts: { to_review: lists.to_review.length, issues: lists.issues.length },
      });
    }),
    http.post("*/api/finance/commissions/:id/:step", async ({ request, params }) => {
      const text = await request.text();
      const path = `${params.id}/${params.step}`;
      sent.push({ path, body: text ? JSON.parse(text) : null });
      return answer(path);
    }),
    ...["partner", "partner/settlement"].map((step) =>
      http.all(`*/api/finance/commissions/:id/${step}`, async ({ request, params }) => {
        const text = await request.text();
        const path = `${request.method} ${params.id}/${step}${new URL(request.url).search}`;
        sent.push({ path, body: text ? JSON.parse(text) : null });
        return answer(path);
      }),
    ),
  );
  render(
    <QueryClientProvider client={client}>
      <NuqsTestingAdapter searchParams={search} hasMemory>
        <PageLeftBehind>
          <CommissionsPage />
        </PageLeftBehind>
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
  return client;
}

const press = async (label: string | RegExp) => userEvent.click(await screen.findByRole("button", { name: label }));
const fill = (label: string, value: string, within_: HTMLElement = document.body) =>
  fireEvent.change(within(within_).getByLabelText(label), { target: { value } });
const part = (number: number) => screen.getByRole("group", { name: `Parcela ${number}` });
const amounts = () => screen.getAllByLabelText<HTMLInputElement>("Valor em reais").map(({ value }) => value);
const review = async (id = "a") => {
  await press(`Revisar ${name(id)}`);
  await screen.findByRole("dialog", { name: "Revisar comissão" });
  await screen.findByLabelText("Categoria");
};
const confirm = () => press("Confirmar comissão");

describe("confirmed before the categories arrive", () => {
  const openHeld = async () => {
    const { held, release } = heldRequest();
    catalogHeld = held;
    open();
    await press(`Revisar ${name("a")}`);
    await screen.findByRole("dialog", { name: "Revisar comissão" });
    return release;
  };

  it("waits for them and confirms in one click", async () => {
    const release = await openHeld();
    await confirm();
    expect(await screen.findByRole("button", { name: "Salvando…" })).toBeInTheDocument();
    release();
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ path: "a/confirmation", body: { category: "diretas" } });
  });

  it("still asks about a difference between the installments and the commission", async () => {
    const release = await openHeld();
    fill("Receber em", "2");
    fill("Valor em reais", "1,00", await screen.findByRole("group", { name: "Parcela 1" }));
    await confirm();
    await screen.findByRole("button", { name: "Salvando…" });
    release();
    expect(await screen.findByRole("alertdialog", { name: "Confirmar com diferença?" })).toBeInTheDocument();
    expect(sent).toEqual([]);
    await press("Confirmar assim");
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toMatchObject({ accepts_difference: true });
  });
});

describe("who sees it", () => {
  it("asks who has no company book to talk to the owner, without asking the API", async () => {
    books = [personal];
    open();
    expect(await screen.findByText("Você precisa ter acesso a um livro da empresa para ver as comissões.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Criar livro" })).not.toBeInTheDocument();
  });

  it("shows the waiting commissions to the owner without a company book, who creates one before reviewing", async () => {
    books = [];
    permissions.push("finance:manage");
    open();
    expect(await screen.findByText(name("a"))).toBeInTheDocument();
    expect(screen.getByText(/^As comissões entram num livro do tipo Empresa \(PJ\), mesmo que você trabalhe sem empresa aberta/)).toBeVisible();
    expect(screen.getByRole("link", { name: "Criar livro" })).toHaveAttribute(
      "href",
      "/financeiro/ajustes?secao=livros&novo=comissoes",
    );
    expect(screen.queryByRole("button", { name: /^Revisar/ })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: `Descartar ${name("a")}` })).toBeInTheDocument();
  });

  it("takes the values away when the access ends", async () => {
    const client = open();
    await screen.findByText(name("a"));
    server.use(http.get("*/api/finance/commissions", () => refuse(403, "forbidden")));
    await act(() => client.invalidateQueries({ queryKey: ["finance"] }));
    expect(await screen.findByText("Fale com o titular da conta.")).toBeInTheDocument();
    expect(screen.queryByText(name("a"))).not.toBeInTheDocument();
  });

  it("names without a link the deal whose page does not open", async () => {
    lists.to_review = [commission("a", { deal: { id: "d", property_title: "Casa a", buyer_name: "Cliente Exemplo", can_open: false } })];
    open();
    expect(await screen.findByText(name("a"))).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Casa a/ })).not.toBeInTheDocument();
  });

  it("links the deal only for who opens Negócios, and names it by the date when it cannot be read", async () => {
    permissions = ["finance:access"];
    lists.to_review = [commission("a", { deal: { id: "d", can_open: true } })];
    open();
    expect(await screen.findByText("Negócio fechado em 20/12/2026")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Negócio fechado/ })).not.toBeInTheDocument();
  });
});

describe("the lists", () => {
  it("shows what waits, with the counts, and the deal that has another pending matter", async () => {
    lists.to_review = [commission("a", { has_other_issue: true })];
    lists.issues = [commission("c", { status: "issue" })];
    open();
    expect(await screen.findByRole("link", { name: name("a") })).toHaveAttribute("href", "/negocios/negocio-a");
    const again =
      "Este negócio foi reaberto, e a comissão de antes ainda está no livro. Confira em Lançamentos e confirme aqui só o que falta receber.";
    expect(screen.getByText(again)).toBeInTheDocument();
    await review();
    expect(within(screen.getByRole("dialog")).getByText(again)).toBeInTheDocument();
    await press("Cancelar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByText(/^2,6% de/)).toHaveTextContent("2,6% de R$ 350.000,00");
    const picker = screen.getByRole("combobox", { name: "Mostrar" });
    await waitFor(() =>
      expect(within(picker).getAllByRole("option").map(({ textContent }) => textContent)).toEqual([
        "A revisar (1)",
        "Pendências (1)",
        "Confirmadas",
        "Encerradas",
      ]),
    );
    await userEvent.selectOptions(picker, "Pendências (1)");
    expect(await screen.findByText("Negócio reaberto depois do recebimento")).toBeInTheDocument();
    expect(picker).toHaveFocus();
  });

  it("explains each reason of a pending matter, and never says received for a transfer", async () => {
    const entries = { settled_count: 1, pending_count: 1, received: 400_000, pending: 400_000 };
    const inBook = { status: "issue", amount: 800_000, book: { id: "empresa", name: "Empresa Exemplo" } } as const;
    lists.issues = [
      commission("a", { ...inBook, issue_reason: "received", entries }),
      commission("b", { ...inBook, issue_reason: "transfer", entries: { ...entries, received: 0 } }),
    ];
    open("?ver=pendencias&livro=pessoal");
    const [received, linked] = (await screen.findAllByText(/^Ainda aguardando/)).map(
      (text) => text.closest("li") as HTMLElement,
    );
    expect(received).toHaveTextContent("Já recebido: R$ 4.000,00");
    expect(received).toHaveTextContent("Nada foi alterado. Decida o que fazer");
    expect(linked).toHaveTextContent("Negócio reaberto com parcela ligada a uma transferência");
    expect(linked).toHaveTextContent("Desfaça a ligação, decida o que fazer com os lançamentos");
    expect(linked).not.toHaveTextContent("Já recebido");
    expect(within(received).getByRole("link", { name: `Ver lançamentos de ${name("a")}` })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos?livro=empresa&comissao=a",
    );
  });

  it("shows the confirmed and the resolved with what was received", async () => {
    const confirmed = { status: "confirmed", amount: 750_000, book: { id: "empresa", name: "Empresa Exemplo" } } as const;
    lists.confirmed = [
      commission("a", { ...confirmed, entries: { settled_count: 1, pending_count: 2, received: 1, pending: 2 } }),
      commission("b", { ...confirmed, status: "resolved", resolved_on: "2026-12-21" }),
    ];
    open("?ver=confirmadas");
    expect(await screen.findByText("1 de 3 recebidas")).toBeInTheDocument();
    expect(screen.getAllByText("R$ 7.500,00")).toHaveLength(2);
    expect(screen.getByText("Todos os lançamentos foram cancelados ou excluídos.")).toBeInTheDocument();
    expect(screen.getByText("Negócio reaberto. Pendência resolvida em 21/12/2026.")).toBeInTheDocument();
  });

  it("says why each one is closed, and restores only the discarded", async () => {
    lists.closed = [
      commission("a", { status: "discarded", reviewed_on: "2026-12-21" }),
      commission("b", { status: "reopened", reopened_on: "2026-12-21", amount: 800_000 }),
      commission("c", { status: "reopened", reopened_on: "2026-12-20" }),
    ];
    const client = open("?ver=encerradas");
    expect(await screen.findByText("Descartada em 21/12/2026.")).toBeInTheDocument();
    expect(
      screen.getByText("O negócio foi reaberto em 21/12/2026. Os lançamentos passaram para Cancelado."),
    ).toBeInTheDocument();
    expect(screen.getByText("O negócio foi reaberto em 20/12/2026.")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /^Restaurar/ })).toHaveLength(1);
    answer = () => {
      lists.closed.shift();
      return saved({ status: "to_review" });
    };
    const restore = screen.getByRole("button", { name: `Restaurar ${name("a")}` });
    act(() => {
      restore.click();
      restore.click();
    });
    expect(await screen.findByText("Comissão de volta em A revisar.")).toBeInTheDocument();
    await waitFor(() => expect(client.isMutating()).toBe(0));
    expect(sent).toEqual([{ path: "a/restore", body: null }]);
  });

  it("shows what came in only when it is not what was confirmed", async () => {
    const book = { id: "empresa", name: "Empresa Exemplo" };
    const of = (id: string, received: number, pending: number, settled_count: number) =>
      commission(id, {
        status: "confirmed",
        amount: 266_668,
        book,
        entries: { received, pending, settled_count, pending_count: pending > 0 ? 1 : 0 },
      });
    lists.confirmed = [of("menos", 250_000, 0, 1), of("igual", 266_668, 0, 1), of("parte", 133_334, 133_334, 1), of("nada", 0, 200_000, 0)];
    open("?ver=confirmadas");
    const links = await screen.findAllByRole("link", { name: /^Ver lançamentos de/ });
    const cards = links.map((link) => link.closest("li")!);
    const received = cards.map((card) => /Recebido: R\$\s?[\d.,]+/.exec(card.textContent ?? "")?.[0].replace(/\s/g, " "));
    expect(received).toEqual(["Recebido: R$ 2.500,00", undefined, undefined, undefined]);
    expect(cards[0]).toHaveTextContent(/2\.666,68/);
  });

  it("shows the empty texts and the error", async () => {
    lists.to_review = [];
    const client = open();
    expect(await screen.findByText("Nenhuma comissão para revisar")).toBeInTheDocument();
    expect(
      screen.getByText("Quando um negócio com honorários for fechado, a comissão aparece aqui em alguns segundos."),
    ).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Mostrar" }), "Confirmadas");
    expect(await screen.findByText("Nenhuma comissão confirmada.")).toBeInTheDocument();
    server.use(http.get("*/api/finance/commissions", () => refuse(422, "validation")));
    await act(() => client.resetQueries({ queryKey: ["finance", "commissions"] }));
    expect(await screen.findByText("Não foi possível carregar as comissões.")).toBeInTheDocument();
  });

  it("goes to the last page when the one in the address is gone", async () => {
    open("?pagina=3");
    server.use(
      http.get("*/api/finance/commissions", ({ request }) => {
        const page = Number(new URL(request.url).searchParams.get("page"));
        return HttpResponse.json({
          data: page === 2 ? lists.to_review : [],
          meta: { page, per_page: 20, total: 22 },
          counts: { to_review: 22, issues: 0 },
        });
      }),
    );
    expect(await screen.findByRole("link", { name: name("a") })).toBeInTheDocument();
  });

  it("is a table with links from 768 px", async () => {
    showAt(1280);
    total = 45;
    open("?pagina=2");
    expect(await screen.findByRole("table", { name: "A revisar, página 2 de 3" })).toBeInTheDocument();
    const nav = screen.getByRole("navigation", { name: "Comissões" });
    expect(within(nav).getByRole("link", { name: /^A revisar/ })).toHaveAttribute("aria-current", "page");
    expect(within(nav).getByRole("link", { name: "Encerradas" })).toHaveAttribute(
      "href",
      "/financeiro/comissoes?ver=encerradas",
    );
  });
});

describe("the steps of a row", () => {
  it("discards after asking and leaves the focus on the next row", async () => {
    open();
    answer = () => {
      lists.to_review.shift();
      return saved({ status: "discarded" });
    };
    await press(`Descartar ${name("a")}`);
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar a comissão?" });
    expect(sent).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Descartar comissão" }));
    expect(await screen.findByText("Comissão descartada.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(name("a"))).not.toBeInTheDocument());
    expect(sent).toEqual([{ path: "a/discard", body: null }]);
    await waitFor(() => expect(screen.getByRole("link", { name: name("b") }).closest("li")).toHaveFocus());
  });

  it("never says that discarding failed when its answer was lost", async () => {
    open();
    answer = () => refuse(500, "internal");
    await press(`Descartar ${name("a")}`);
    await press("Descartar comissão");
    const doubt = "Não deu para confirmar se a comissão do negócio fechado em 20/12/2026 foi descartada. Confira em Comissões antes de repetir.";
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    expect(screen.queryByText(/^Não foi possível concluir/)).not.toBeInTheDocument();
  });

  it("still says that it may have been discarded when the next try is refused because it changed", async () => {
    open();
    for (const [times, failure] of [refuse(500, "internal"), refuse(409, "conflict")].entries()) {
      answer = () => failure;
      await press(`Descartar ${name("a")}`);
      await press("Descartar comissão");
      await waitFor(() => expect(sent).toHaveLength(times + 1));
      expect(await screen.findByText(/^Não deu para confirmar se a comissão do negócio fechado em 20\/12\/2026 foi descartada\./)).toBeInTheDocument();
      await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
      await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    }
    expect(screen.queryByText(/não foi salva/)).not.toBeInTheDocument();
  });

  it.each([
    ["Descartar", "to_review", "", {}, "Descartar comissão"],
    ["Marcar como resolvida:", "issues", "?ver=pendencias", { status: "issue", issue_reason: "received" }, "Marcar como resolvida"],
    ["Restaurar", "closed", "?ver=encerradas", { status: "discarded" }, undefined],
  ] as const)("says that “%s” waits for the reading after a lost answer, and sends the next try once", async (label, view, search, changes, confirmLabel) => {
    lists[view] = [commission("a", changes)];
    open(search);
    const button = await screen.findByRole("button", { name: `${label} ${name("a")}` });
    const step = async () => {
      await userEvent.click(button);
      if (confirmLabel) await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: confirmLabel }));
    };
    const { held, release } = heldRequest();
    server.use(
      http.get("*/api/finance/commissions", async () => {
        await held;
      }),
    );
    answer = () => refuse(500, "internal");
    await step();
    expect(await screen.findByText(/^Não deu para confirmar se a comissão/)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await userEvent.click(button);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(button).toHaveAccessibleName(`Aguarde… ${label} ${name("a")}`);
    expect(button).toHaveTextContent(/^Aguarde…$/);
    expect(button).toHaveAttribute("aria-disabled", "true");
    release();
    await waitFor(() => expect(button).toHaveAccessibleName(`${label} ${name("a")}`));
    expect(sent).toHaveLength(1);
    await step();
    await waitFor(() => expect(sent).toHaveLength(2));
  });

  it("does not take the focus from the sheet opened while the answer was on the way", async () => {
    open();
    let arrive = () => {};
    answer = () =>
      new Promise((resolve) => {
        arrive = () => {
          lists.to_review.shift();
          resolve(saved({ status: "discarded" }));
        };
      });
    await press(`Descartar ${name("a")}`);
    await press("Descartar comissão");
    await waitFor(() => expect(sent).toHaveLength(1));
    await review("b");
    const amount = screen.getByLabelText("Valor da comissão em reais");
    await userEvent.type(amount, "1");
    arrive();
    expect(await screen.findByText("Comissão descartada.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(name("a"))).not.toBeInTheDocument());
    expect(amount).toHaveFocus();
    expect(screen.getByRole("dialog", { name: "Revisar comissão" })).toBeInTheDocument();
  });

  it.each([
    [409, "refused", "Esta comissão já foi revisada.", "Esta comissão já foi revisada."],
    [409, "conflict", "x", /^Sua alteração não foi salva/],
    [404, "not_found", "x", "Não encontramos este registro. Ele pode já ter sido removido ou ter saído da sua lista."],
  ])("says what happened and reloads after %s %s", async (status, code, message, shown) => {
    open();
    answer = () => {
      lists.to_review.shift();
      return refuse(status, code, message);
    };
    await press(`Descartar ${name("a")}`);
    await press("Descartar comissão");
    expect(await screen.findByText(shown)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(name("a"))).not.toBeInTheDocument());
  });

  it("marks a pending matter as resolved", async () => {
    lists.issues = [commission("a", { status: "issue", issue_reason: "received" })];
    open("?ver=pendencias");
    await press(`Marcar como resolvida: ${name("a")}`);
    const dialog = await screen.findByRole("alertdialog", { name: "Marcar como resolvida?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como resolvida" }));
    expect(await screen.findByText("Pendência resolvida.")).toBeInTheDocument();
    expect(sent).toEqual([{ path: "a/resolution", body: null }]);
  });
});

describe("the review", () => {
  it("confirms a single payment with the suggested category, and links to the entries", async () => {
    open();
    await review();
    expect(screen.getByLabelText("Categoria")).toHaveValue("diretas");
    expect(screen.getByText("Empresa Exemplo · Empresa (PJ)")).toBeInTheDocument();
    expect(screen.queryByText(/O valor no negócio continua/)).not.toBeInTheDocument();
    answer = () => {
      lists.to_review.shift();
      return saved();
    };
    await confirm();
    expect(await screen.findByText("Comissão confirmada. Quando receber, em Lançamentos, toque em Marcar como efetivado.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        path: "a/confirmation",
        body: {
          book: "empresa",
          amount: 800_000,
          category: "diretas",
          date: "2026-12-22",
          installments: 1,
          accepts_difference: false,
        },
      },
    ]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { name: "A revisar" })).toHaveFocus());
    await press("Ver lançamentos");
    expect(push).toHaveBeenCalledWith("/financeiro/lancamentos?livro=empresa&comissao=a");
  });

  it("splits by month, keeps what was edited and starts over with Dividir igualmente", async () => {
    open();
    await review();
    fill("Valor da comissão em reais", "1.000,00");
    expect(screen.getByText(/O valor no negócio continua/)).toHaveTextContent("R$ 8.000,00.");
    fill("Receber em", "3");
    expect(amounts()).toEqual(["333,34", "333,33", "333,33"]);
    expect(within(part(3)).getByLabelText("Data")).toHaveValue("2027-02-22");
    expect(screen.getByText(/^Cria 3 receitas aguardando no livro Empresa Exemplo/)).toBeInTheDocument();

    fill("Data da 1ª parcela", "2026-10-31");
    expect(within(part(2)).getByLabelText("Data")).toHaveValue("2026-11-30");
    fill("Data", "2026-12-05", part(2));
    fill("Valor em reais", "300,00", part(2));
    fill("Valor da comissão em reais", "1.100,00");
    expect(amounts()).toEqual(["333,34", "300,00", "333,33"]);
    expect(within(part(2)).getByLabelText("Data")).toHaveValue("2026-12-05");
    expect(screen.getByText(/^Soma das parcelas/)).toHaveTextContent("R$ 966,67. Faltam R$ 133,33.");
    fill("Data", "2026-11-01", part(1));
    expect(screen.getByLabelText("Data da 1ª parcela")).toHaveValue("2026-11-01");

    await press("Dividir igualmente");
    expect(amounts()).toEqual(["366,68", "366,66", "366,66"]);
    expect(within(part(2)).getByLabelText("Data")).toHaveValue("2026-12-01");
    fill("Receber em", "1");
    expect(screen.queryByRole("group", { name: "Parcela 1" })).not.toBeInTheDocument();
  });

  it("divides again when the same amount comes back after the number of installments changed", async () => {
    open();
    await review();
    fill("Valor da comissão em reais", "");
    fill("Receber em", "3");
    fill("Valor da comissão em reais", "8.000,00");
    expect(amounts()).toEqual(["2.666,68", "2.666,66", "2.666,66"]);
    await confirm();
    await waitFor(() => expect(sent[0]?.body?.parts).toHaveLength(3));
  });

  it("never shows or sends the parts of another number of installments", async () => {
    open();
    await review();
    fill("Receber em", "3");
    fill("Data da 1ª parcela", "");
    fill("Receber em", "5");
    expect(screen.queryByRole("group", { name: "Parcela 1" })).not.toBeInTheDocument();
    fill("Data da 1ª parcela", "2026-12-22");
    expect(amounts()).toHaveLength(5);
    await confirm();
    await waitFor(() => expect(sent[0]?.body?.parts).toHaveLength(5));
  });

  it("follows the amount and the date typed while the number of installments was empty", async () => {
    open();
    await review();
    fill("Receber em", "2");
    fill("Receber em", "");
    fill("Valor da comissão em reais", "7.000,00");
    fireEvent.change(screen.getAllByLabelText("Data")[0], { target: { value: "2026-12-28" } });
    fill("Receber em", "2");
    expect(amounts()).toEqual(["3.500,00", "3.500,00"]);
    await confirm();
    await waitFor(() =>
      expect(sent[0]?.body?.parts).toEqual([
        { date: "2026-12-28", amount: 350_000 },
        { date: "2027-01-28", amount: 350_000 },
      ]),
    );
  });

  it("asks again when the difference changes after the person agreed", async () => {
    open();
    await review();
    fill("Receber em", "2");
    fill("Valor em reais", "3.900,00", part(2));
    await confirm();
    answer = () => HttpResponse.error();
    await press("Confirmar assim");
    await screen.findByText(/^Não deu para confirmar se foi salvo/);
    fill("Valor em reais", "3.800,00", part(2));
    await confirm();
    expect(await screen.findByRole("alertdialog", { name: "Confirmar com diferença?" })).toHaveTextContent("R$ 7.800,00");
    expect(sent).toHaveLength(1);
  });

  it("says what was saved first when the answer was lost and the amount changed", async () => {
    open();
    await review();
    answer = () => HttpResponse.error();
    await confirm();
    await screen.findByText(/^Não deu para confirmar se foi salvo/);
    fill("Valor da comissão em reais", "7.000,00");
    answer = () => saved();
    await confirm();
    const notice = await screen.findByText(/^Esta comissão já estava confirmada/);
    expect(notice).toHaveTextContent("com R$ 8.000,00 no livro Empresa Exemplo. Vale o que já estava gravado.");
    expect(notice.closest("[data-sonner-toast]")).toHaveAttribute("data-type", "warning");
  });

  it("says that another division was saved first, on another device", async () => {
    open();
    await review();
    fill("Receber em", "3");
    await confirm();
    const notice = await screen.findByText(/^Esta comissão já estava confirmada/);
    expect(notice).toHaveTextContent(
      "com outra divisão em parcelas, no livro Empresa Exemplo. Vale o que já estava gravado: confira em Lançamentos.",
    );
    expect(notice.closest("[data-sonner-toast]")).toHaveAttribute("data-type", "warning");
    expect(screen.getByRole("button", { name: "Ver lançamentos" })).toBeInTheDocument();
  });

  it("keeps the focus on a part clicked right after the amount was typed", async () => {
    open();
    await review();
    fill("Receber em", "2");
    const amount = screen.getByLabelText("Valor da comissão em reais");
    await userEvent.clear(amount);
    await userEvent.type(amount, "1000");
    const field = within(part(2)).getByLabelText("Valor em reais");
    await userEvent.click(field);
    expect(amount).toHaveValue("1.000,00");
    expect(field).toHaveFocus();
  });

  it("asks before confirming a difference, and does not ask again for the same amounts", async () => {
    open();
    await review();
    fill("Receber em", "2");
    fill("Valor em reais", "3.900,00", part(2));
    await confirm();
    const dialog = await screen.findByRole("alertdialog", { name: "Confirmar com diferença?" });
    expect(dialog).toHaveTextContent("As parcelas somam R$ 7.900,00 e a comissão é de R$ 8.000,00.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Rever parcelas" }));
    expect(sent).toEqual([]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Parcelas" })).toHaveFocus());

    answer = () => HttpResponse.error();
    await confirm();
    await press("Confirmar assim");
    expect(await screen.findByText(/^Não deu para confirmar se foi salvo/)).toBeInTheDocument();
    answer = () => saved(inTwoParts);
    await confirm();
    expect(await screen.findByText("Comissão confirmada. Quando receber, em Lançamentos, toque em Marcar como efetivado.")).toBeInTheDocument();
    expect(sent).toHaveLength(2);
    expect(sent[0]).toEqual(sent[1]);
    expect(sent[0].body).toMatchObject({ amount: 800_000, accepts_difference: true });
    expect(sent[0].body?.parts).toEqual([
      { date: "2026-12-22", amount: 400_000 },
      { date: "2027-01-22", amount: 390_000 },
    ]);
  });

  describe("when the money may already be in the book", () => {
    const pix = { id: "pix", amount: 800_000, date: "2026-12-10", description: "Pix Inventado", count: 1, status: "settled" };
    const ask = (more: Partial<typeof pix> = {}) => () =>
      HttpResponse.json(
        { error: { code: "similar_income", message: "Já existe", field: null, similar_income: { ...pix, ...more } } },
        { status: 409 },
      );
    const question = () => screen.findByRole("group", { name: "Este dinheiro já está no livro?" });
    const inMemory = (client: ReturnType<typeof open>) =>
      JSON.stringify([
        client.getQueryCache().getAll().map(({ state }) => state),
        client.getMutationCache().getAll().map(({ state }) => ({ ...state, error: state.error && { ...state.error } })),
      ]).includes("Pix Inventado");

    it("asks with what is there, keeps what was typed and confirms with the income that the person saw", async () => {
      open();
      await review();
      fill("Receber em", "2");
      fill("Valor em reais", "3.900,00", part(2));
      answer = ask();
      await confirm();
      await press("Confirmar assim");
      const asked = await question();
      expect(asked).toHaveFocus();
      expect(asked).toHaveTextContent(
        "O livro Empresa Exemplo já tem uma receita parecida: Pix Inventado, R$ 8.000,00, em 10/12/2026.",
      );
      expect(screen.queryByRole("button", { name: "Recarregar" })).not.toBeInTheDocument();
      expect(amounts()).toEqual(["4.000,00", "3.900,00"]);
      expect(sent[0].body).not.toHaveProperty("similar_income_id");

      answer = () => saved(inTwoParts);
      await press("É outro dinheiro");
      expect(await screen.findByText(/^Comissão confirmada\./)).toBeInTheDocument();
      expect(sent).toHaveLength(2);
      expect(sent[1].body).toEqual({ ...sent[0].body, similar_income_id: "pix" });
      expect(sent[1].body).toMatchObject({ accepts_difference: true });
    });

    it("asks again about another income, and says how many there are", async () => {
      open();
      await review();
      answer = ask();
      await confirm();
      await question();
      answer = ask({ id: "ted", description: "Ted Inventada", count: 3 });
      await press("É outro dinheiro");
      expect(await screen.findByText(/já tem 3 receitas parecidas\. A mais próxima: Ted Inventada/)).toBeInTheDocument();
      expect(await question()).toHaveFocus();
      await press("É outro dinheiro");
      await waitFor(() => expect(sent).toHaveLength(3));
      expect(sent[2].body).toMatchObject({ similar_income_id: "ted" });
    });

    it("says how not to count it twice, and sends nothing by itself", async () => {
      open();
      await review();
      answer = ask();
      await confirm();
      await question();
      await press("É esta comissão");
      const steps = screen.getByRole("group", { name: "Para não contar duas vezes" });
      expect(steps).toHaveFocus();
      expect(within(steps).getAllByRole("listitem").map(({ textContent }) => textContent)).toEqual([
        "Em Lançamentos, mude a situação desta receita para Cancelado.",
        "Volte aqui, ponha a data 10/12/2026 na parcela que já entrou e confirme a comissão.",
        "Em Lançamentos, toque em Marcar como efetivado nessa parcela. Se usa contas, escolha a conta no lançamento.",
      ]);
      expect(steps).toHaveAccessibleDescription(/mude a situação desta receita para Cancelado/);
      expect(within(steps).getByRole("link", { name: "Ver receitas do mês" })).toHaveAttribute(
        "href",
        "/financeiro/lancamentos?livro=empresa&ano=2026&mes=12&grupo=receita",
      );
      await press("Voltar à pergunta");
      expect(await question()).toHaveFocus();
      expect(await question()).toHaveAccessibleDescription(/já tem uma receita parecida: Pix Inventado/);
      expect(sent).toHaveLength(1);
    });

    it("does not ask to settle what did not come in yet", async () => {
      open();
      await review();
      answer = ask({ status: "pending" });
      await confirm();
      expect(await question()).toHaveTextContent("Pix Inventado, R$ 8.000,00, aguardando, prevista para 10/12/2026.");
      await press("É esta comissão");
      const steps = screen.getByRole("group", { name: "Para não contar duas vezes" });
      expect(within(steps).getAllByRole("listitem").map(({ textContent }) => textContent)).toEqual([
        "Em Lançamentos, mude a situação desta receita para Cancelado.",
        "Volte aqui e confirme a comissão.",
      ]);
      answer = () => saved();
      await confirm();
      expect(await screen.findByText("Comissão confirmada. Quando receber, em Lançamentos, toque em Marcar como efetivado.")).toBeInTheDocument();
    });

    it("keeps the steps and the form while the income is cancelled on the other page", async () => {
      const client = open();
      await review();
      fill("Valor da comissão em reais", "7.500,00");
      answer = ask();
      await confirm();
      await question();
      await press("É esta comissão");
      await hidePage(true);
      await act(() => client.invalidateQueries({ queryKey: ["finance"] }));
      await hidePage(false);
      expect(screen.getByText(/^Volte aqui, ponha a data 10\/12\/2026 na parcela/)).toBeInTheDocument();
      expect(screen.getByRole("group", { name: "Para não contar duas vezes" })).toHaveFocus();
      expect(screen.getByLabelText("Valor da comissão em reais")).toHaveValue("7.500,00");
      fill("Data", "2026-12-10");
      answer = () => saved({ amount: 750_000 });
      await confirm();
      expect(
        await screen.findByText(
          "Comissão confirmada. Agora, em Lançamentos, toque em Marcar como efetivado na parcela de R$ 7.500,00, com a data 10/12/2026.",
        ),
      ).toBeInTheDocument();
      expect(sent[1].body).toMatchObject({ amount: 750_000, date: "2026-12-10" });
      expect(sent[1].body).not.toHaveProperty("similar_income_id");
      expect(inMemory(client)).toBe(false);
    });

    it.each([
      ["another day", "2026-12-15", "8.000,00", " de R$ 8.000,00"],
      ["another day and amount", "2026-12-15", "7.000,00", ""],
    ])("never says the income in the last notice: an installment of %s", async (_, date, amount, which) => {
      open();
      await review();
      fill("Data", date);
      fill("Valor da comissão em reais", amount);
      answer = ask();
      await confirm();
      await question();
      await press("É esta comissão");
      answer = () => saved({ amount: Number(amount[0]) * 100_000 });
      await confirm();
      expect(await screen.findByText(`Comissão confirmada. Agora, em Lançamentos, toque em Marcar como efetivado na parcela${which}.`)).toBeInTheDocument();
    });

    it("keeps the steps when the confirmation fails", async () => {
      open();
      await review();
      answer = ask();
      await confirm();
      await question();
      await press("É esta comissão");
      answer = () => refuse(500, "internal");
      await confirm();
      expect(await screen.findByRole("alert")).toBeInTheDocument();
      expect(screen.getByRole("group", { name: "Para não contar duas vezes" })).toBeInTheDocument();
      answer = ask();
      await confirm();
      expect(await question()).toHaveFocus();
    });

    it("forgets that it was other money when the person changes the answer", async () => {
      open();
      await review();
      answer = ask();
      await confirm();
      await question();
      answer = () => refuse(500, "internal");
      await press("É outro dinheiro");
      expect(await screen.findByRole("alert")).toBeInTheDocument();
      expect(sent[1].body).toHaveProperty("similar_income_id");
      await press("É esta comissão");
      answer = () => saved();
      await confirm();
      await waitFor(() => expect(sent).toHaveLength(3));
      expect(sent[2].body).not.toHaveProperty("similar_income_id");
    });

    it("says only that there is one when the book was changed before the answer", async () => {
      books = [company, branch, personal];
      const client = open();
      await review();
      const { held, release } = heldRequest();
      answer = async () => {
        await held;
        return ask()();
      };
      await confirm();
      await waitFor(() => expect(sent).toHaveLength(1));
      await userEvent.selectOptions(screen.getByLabelText("Livro"), "filial");
      release();
      const alert = await within(screen.getByRole("dialog")).findByRole("alert");
      expect(alert).toHaveTextContent(/^A comissão não foi confirmada: o livro já tem uma receita parecida\./);
      expect(screen.queryByText(/Pix Inventado/)).not.toBeInTheDocument();
      expect(inMemory(client)).toBe(false);
    });

    it("leaves the memory with the sheet, with the book on the form and with the lost book", async () => {
      books = [company, branch, personal];
      const client = open();
      await review();
      answer = ask();
      await confirm();
      await question();
      expect(inMemory(client)).toBe(true);
      await userEvent.selectOptions(screen.getByLabelText("Livro"), "filial");
      expect(inMemory(client)).toBe(false);

      await userEvent.selectOptions(screen.getByLabelText("Livro"), "empresa");
      await waitFor(() => expect(screen.getByLabelText("Categoria")).toHaveValue("diretas"));
      await confirm();
      await question();
      books = [branch, personal];
      await act(() => client.invalidateQueries({ queryKey: ["finance", "books"] }));
      await waitFor(() => expect(screen.queryByText(/Pix Inventado/)).not.toBeInTheDocument());
      await press("Cancelar");
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(inMemory(client)).toBe(false);
    });

    it("tells who closed the sheet that nothing was confirmed, without what the book has", async () => {
      const client = open();
      await review();
      const { held, release } = heldRequest();
      answer = async () => {
        await held;
        return ask()();
      };
      await confirm();
      await waitFor(() => expect(sent).toHaveLength(1));
      await press("Cancelar");
      if (screen.queryByRole("button", { name: "Descartar" })) await press("Descartar");
      release();
      expect(await screen.findByText(/^A comissão não foi confirmada: o livro já tem uma receita parecida\./)).toBeInTheDocument();
      expect(screen.queryByText(/Pix Inventado/)).not.toBeInTheDocument();
      expect(inMemory(client)).toBe(false);
    });
  });

  it("points each wrong field and sends nothing", async () => {
    open();
    await review();
    fill("Receber em", "2");
    fill("Valor em reais", "", part(2));
    fill("Receber em", "");
    await confirm();
    expect(await screen.findByText("Informe de 1 a 120.")).toBeInTheDocument();
    expect(within(part(2)).getByText("Preencha este campo.")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("offers only the company books, and the category follows the book", async () => {
    books = [company, branch, personal];
    open("?livro=filial");
    await review();
    const picker = screen.getByLabelText("Livro");
    expect(picker).toHaveValue("filial");
    expect(within(picker).getAllByRole("option")).toHaveLength(2);
    expect(screen.getByLabelText("Categoria")).toHaveValue("");
    await userEvent.selectOptions(picker, "empresa");
    await waitFor(() => expect(screen.getByLabelText("Categoria")).toHaveValue("diretas"));
    await userEvent.selectOptions(picker, "filial");
    await waitFor(() => expect(screen.getByLabelText("Categoria")).toHaveValue(""));
  });

  it.each([
    ["reopened", /^O negócio foi reaberto, e os lançamentos/],
    ["issue", /^Comissão confirmada, mas o negócio foi reaberto depois/],
  ] as const)("does not say only that it was confirmed when the answer is %s", async (status, text) => {
    open();
    await review();
    answer = () => saved({ status });
    await confirm();
    expect((await screen.findByText(text)).closest("[data-sonner-toast]")).toHaveAttribute("data-type", "warning");
    expect(screen.queryByText(/^Comissão confirmada\./)).not.toBeInTheDocument();
  });

  it("shows the refusal and reloads the list behind the sheet", async () => {
    open();
    await review();
    answer = () => {
      lists.to_review.shift();
      return refuse(409, "refused", "Esta comissão já foi revisada.");
    };
    await confirm();
    expect(await screen.findByText("Esta comissão já foi revisada.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(name("a"), { selector: "a" })).not.toBeInTheDocument());
    expect(screen.queryByRole("button", { name: "Recarregar" })).not.toBeInTheDocument();
  });

  it("offers to reload after a conflict", async () => {
    open();
    await review();
    answer = () => {
      lists.to_review.shift();
      return refuse(409, "conflict");
    };
    await confirm();
    await press("Recarregar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.queryByText(name("a"))).not.toBeInTheDocument());
  });

  it("keeps what is typed when the list loses the commission", async () => {
    const client = open();
    await review();
    fill("Valor da comissão em reais", "7.500,00");
    lists.to_review = [];
    await act(() => client.invalidateQueries({ queryKey: ["finance"] }));
    expect(screen.getByLabelText("Valor da comissão em reais")).toHaveValue("7.500,00");
  });

  it("keeps what is typed when the list is emptied by the anonymization of a customer", async () => {
    const client = open();
    await review();
    fill("Valor da comissão em reais", "7.000,00");
    fill("Receber em", "2");
    lists.to_review = [];
    await act(() => client.resetQueries({ queryKey: ["finance", "commissions"] }));
    expect(await screen.findByText("Nenhuma comissão para revisar")).toBeInTheDocument();
    expect(screen.getByLabelText("Valor da comissão em reais")).toHaveValue("7.000,00");
    expect(amounts()).toEqual(["3.500,00", "3.500,00"]);
  });

  it("leaves the next review alone when the answer of the last one arrives", async () => {
    open();
    await review("a");
    let arrive = () => {};
    answer = () => new Promise((resolve) => (arrive = () => resolve(saved())));
    await confirm();
    await waitFor(() => expect(sent).toHaveLength(1));
    await press("Cancelar");
    await review("b");
    fill("Valor da comissão em reais", "7.500,00");
    arrive();
    expect(await screen.findByText("Comissão confirmada. Quando receber, em Lançamentos, toque em Marcar como efetivado.")).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Revisar comissão" })).toHaveTextContent(name("b"));
    expect(screen.getByLabelText("Valor da comissão em reais")).toHaveValue("7.500,00");
  });
});

describe("the partner of a commission", () => {
  const inBook = {
    status: "confirmed",
    amount: 800_000,
    book: { id: "empresa", name: "Empresa Exemplo" },
    entries: { settled_count: 0, pending_count: 1, received: 0, pending: 800_000 },
    version: 4,
  } as const;
  const partner = (more: Partial<Schemas["CommissionPartnerDto"]> = {}): Schemas["CommissionPartnerDto"] => ({
    name: "Parceira Exemplo",
    creci: "12345",
    creci_state: "GO",
    percentage: "40.0000",
    share: 320_000,
    own: 480_000,
    status: "pending",
    date: "2026-12-30",
    category: "marketing",
    ...more,
  });
  const show = (more: Partial<Commission> = {}) => {
    lists.confirmed = [commission("a", { ...inBook, ...more })];
    return open("?ver=confirmadas");
  };
  const answerWith = (more: Partial<Commission>) => {
    answer = () => {
      lists.confirmed = [commission("a", { ...inBook, version: 5, ...more })];
      return HttpResponse.json({ data: lists.confirmed[0] });
    };
  };
  const row = () => screen.getByRole("link", { name: name("a") }).closest("li")!;
  // The main button of a step waits for a moment, against a double press.
  const pressReady = async (label: string) => {
    await waitFor(() => expect(screen.getByRole("button", { name: label })).toBeEnabled());
    await press(label);
  };

  it("is recorded with a percentage, and says what is of each one before saving", async () => {
    show();
    await press(`Dividir com parceiro: ${name("a")}`);
    const dialog = await screen.findByRole("dialog", { name: "Dividir com parceiro" });
    expect(await within(dialog).findByLabelText("Categoria do gasto")).toHaveValue("pessoas");
    expect(within(dialog).queryByRole("button", { name: "Tirar parceiro" })).not.toBeInTheDocument();
    fill("Nome do parceiro", "Parceira Exemplo", dialog);
    fill("Número do CRECI", "12345", dialog);
    fill("Estado do CRECI", "GO", dialog);
    expect(within(dialog).getByLabelText("Parte do parceiro em %")).not.toBeVisible();
    await pressReady("Continuar");
    await waitFor(() => expect(screen.getByRole("heading", { level: 3, name: "A parte do parceiro" })).toHaveFocus());
    fill("Parte do parceiro em %", "33,3333", dialog);
    expect(dialog).toHaveTextContent(/Parte do parceiroR\$\s2\.666,66Sua parteR\$\s5\.333,34/);
    answerWith({ partner: partner({ percentage: "33.3333", share: 266_666, own: 533_334 }) });
    await pressReady("Salvar parceiro");
    expect(await screen.findByText("Parte do parceiro registrada.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        path: "PUT a/partner",
        body: {
          version: 4,
          name: "Parceira Exemplo",
          creci: "12345",
          creci_state: "GO",
          percentage: "33.3333",
          category: "pessoas",
          date: "2026-12-22",
        },
      },
    ]);
    await waitFor(() => expect(screen.getByRole("button", { name: `Mudar parceiro: ${name("a")}` })).toHaveFocus());
    expect(row()).toHaveTextContent("Parceiro: Parceira Exemplo, CRECI-GO 12345");
    expect(row()).toHaveTextContent("A repassar, previsto para 30/12/2026");
    expect(row()).toHaveTextContent(/Parte do parceiro: R\$\s2\.666,66/);
    expect(row()).toHaveTextContent(/Sua parte: R\$\s5\.333,34/);
  });

  it("sends nothing without the CRECI or above the commission", async () => {
    show();
    await press(`Dividir com parceiro: ${name("a")}`);
    const dialog = await screen.findByRole("dialog", { name: "Dividir com parceiro" });
    await within(dialog).findByLabelText("Nome do parceiro");
    fill("Nome do parceiro", "Parceira Exemplo", dialog);
    await pressReady("Continuar");
    expect(await within(dialog).findByText("Escolha o estado do CRECI.")).toBeVisible();
    fill("Número do CRECI", "12345", dialog);
    fill("Estado do CRECI", "GO", dialog);
    await pressReady("Continuar");
    await userEvent.click(await within(dialog).findByRole("radio", { name: "Valor em reais" }));
    fill("Parte do parceiro em reais", "8.000,01", dialog);
    await pressReady("Salvar parceiro");
    expect(await within(dialog).findByText("A parte do parceiro não pode passar do valor da comissão.")).toBeVisible();
    expect(sent).toEqual([]);
  });

  it("opens with what was recorded, and is removed after asking", async () => {
    show({ partner: partner({ percentage: null }) });
    await press(`Mudar parceiro: ${name("a")}`);
    const dialog = await screen.findByRole("dialog", { name: "Dividir com parceiro" });
    expect(await within(dialog).findByLabelText("Parte do parceiro em reais")).toHaveValue("3.200,00");
    expect(within(dialog).getByLabelText("Categoria do gasto")).toHaveValue("marketing");
    expect(within(dialog).queryByRole("button", { name: "Continuar" })).not.toBeInTheDocument();
    answerWith({ partner: null });
    await press("Tirar parceiro");
    const question = await screen.findByRole("alertdialog", { name: "Tirar o parceiro desta comissão?" });
    expect(sent).toEqual([]);
    await userEvent.click(within(question).getByRole("button", { name: "Tirar parceiro" }));
    expect(await screen.findByText("Parceiro retirado.")).toBeInTheDocument();
    expect(sent).toEqual([{ path: "DELETE a/partner?version=4", body: null }]);
    await waitFor(() => expect(screen.queryByText(/Parceira Exemplo/)).not.toBeInTheDocument());
  });

  it("keeps what was typed when somebody changed the commission first", async () => {
    show({ partner: partner() });
    await press(`Mudar parceiro: ${name("a")}`);
    const dialog = await screen.findByRole("dialog", { name: "Dividir com parceiro" });
    await within(dialog).findByLabelText("Parte do parceiro em %");
    fill("Parte do parceiro em %", "50", dialog);
    answer = () => refuse(409, "conflict");
    await press("Salvar parceiro");
    expect(await within(dialog).findByRole("button", { name: "Recarregar" })).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Parte do parceiro em %")).toHaveValue("50");
  });

  it("is passed on with the day and the account", async () => {
    accounts = [{ id: "conta", name: "Conta Exemplo", version: 1 }];
    show({ partner: partner() });
    await press(`Marcar como repassado: ${name("a")}`);
    const dialog = await screen.findByRole("dialog", { name: "Marcar como repassado" });
    expect(await within(dialog).findByLabelText("Data do repasse")).toHaveValue("2026-12-22");
    expect(dialog).toHaveTextContent("O sistema só registra. Quem paga o parceiro é você.");
    fill("Conta (opcional)", "conta", dialog);
    answerWith({ partner: partner({ status: "settled", date: "2026-12-22" }) });
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como repassado" }));
    expect(await screen.findByText("Repasse registrado.")).toBeInTheDocument();
    expect(sent).toEqual([
      { path: "POST a/partner/settlement", body: { version: 4, date: "2026-12-22", account: "conta" } },
    ]);
    await waitFor(() => expect(row()).toHaveTextContent("Repassado em 22/12/2026"));
  });

  it("only undoes once passed on, and leaves the focus in the row", async () => {
    show({ partner: partner({ status: "settled" }) });
    await screen.findByText("Repassado em 30/12/2026");
    expect(screen.queryByRole("button", { name: /^(Mudar parceiro|Marcar como repassado)/ })).not.toBeInTheDocument();
    await press(`Desfazer repasse de ${name("a")}`);
    answerWith({ partner: partner() });
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Desfazer repasse" }));
    expect(await screen.findByText("Repasse desfeito.")).toBeInTheDocument();
    expect(sent).toEqual([{ path: "DELETE a/partner/settlement?version=4", body: null }]);
    await waitFor(() => expect(row()).toHaveFocus());
  });

  it("never says that undoing failed when its answer was lost", async () => {
    show({ partner: partner({ status: "settled" }) });
    await press(`Desfazer repasse de ${name("a")}`);
    answer = () => refuse(500, "internal");
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Desfazer repasse" }));
    const doubt =
      "Não deu para confirmar se a comissão do negócio fechado em 20/12/2026 teve o repasse desfeito. Confira em Comissões antes de repetir.";
    expect(await screen.findByText(doubt)).toBeInTheDocument();
  });

  it("says that the deal was reopened after passing on, and can only be removed when the reopening closed it", async () => {
    lists.issues = [commission("a", { ...inBook, status: "issue", issue_reason: "passed_on", partner: partner({ status: "settled" }) })];
    lists.closed = [commission("c", { ...inBook, status: "reopened", reopened_on: "2026-12-21", partner: partner({ status: "cancelled" }) })];
    open("?ver=pendencias");
    expect(await screen.findByText("Negócio reaberto depois do repasse ao parceiro")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: `Desfazer repasse de ${name("a")}` })).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Mostrar" }), "Encerradas");
    await press(`Tirar parceiro de ${name("c")}`);
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Tirar parceiro" }));
    await waitFor(() => expect(sent).toEqual([{ path: "DELETE c/partner?version=4", body: null }]));
    expect(screen.queryByRole("button", { name: /^(Mudar|Dividir|Marcar)/ })).not.toBeInTheDocument();
  });

  it.each([
    ["came lower", { settled_count: 1, pending_count: 0, received: 700_000, pending: 0 }, true],
    ["came as confirmed", { settled_count: 1, pending_count: 0, received: 800_000, pending: 0 }, false],
  ])("when the money %s, says or not that the share is of the amount confirmed", async (_, entries, isSaid) => {
    show({ partner: partner(), entries });
    await screen.findByRole("button", { name: `Mudar parceiro: ${name("a")}` });
    expect(within(row()).queryAllByText("“Sua parte” é sobre o valor confirmado, não sobre o recebido.")).toHaveLength(isSaid ? 1 : 0);
  });

  it("shows nothing about a partner in a commission without one", async () => {
    show();
    await screen.findByRole("button", { name: `Dividir com parceiro: ${name("a")}` });
    expect(row()).not.toHaveTextContent(/Parceiro:|Sua parte|repass/);
  });
});
