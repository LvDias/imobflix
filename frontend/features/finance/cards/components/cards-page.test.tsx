import { QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { toast } from "sonner";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { saveUnanswered } from "../../shared/messages";
import { CardsPage } from "./cards-page";
import { cardDays } from "./texts";

type Schemas = components["schemas"];

const push = vi.hoisted(() => vi.fn());
vi.mock("next/navigation", () => ({
  useRouter: () => ({ push }),
  usePathname: () => "/financeiro/cartoes",
  useSearchParams: () => new URLSearchParams(),
}));

const base = "*/api/finance/books";
const inBook = `${base}/empresa`;
const january = "2026-01-05";
const invoicePath = `${inBook}/cards/azul/invoices/:closing`;
const view = `?livro=empresa&cartao=azul&fatura=${january}`;

let cards: Schemas["CardUsageDto"][];
let accounts: Schemas["AccountDto"][];
let invoice: Schemas["InvoiceDto"];
let nextStatus: Schemas["InvoiceStatusDto"] | null;
let place: Schemas["EntryInvoiceDto"];
let sent: { method: string; path: string; body: unknown }[];

const refuse = (status: number, code: string, message = "Recusado", field: string | null = null) =>
  HttpResponse.json({ error: { code, message, field } }, { status });

const entry = (id: string, more: Partial<Schemas["EntryDto"]> = {}): Schemas["EntryDto"] => ({
  id,
  version: 1,
  date: "2025-12-20",
  description: `Compra ${id}`,
  group: "expense",
  category: { id: "marketing", name: "Marketing" },
  payment_method: "credit_card",
  amount: 50_000,
  status: "pending",
  frequency: "once",
  origin: "manual",
  is_linked: false,
  has_hidden_side: false,
  ...more,
});

const payment = (id: string, more: Partial<Schemas["InvoicePaymentDto"]> = {}): Schemas["InvoicePaymentDto"] => ({
  id,
  closing_on: january,
  date: "2026-01-11",
  account: { id: "conta", name: "Conta Exemplo" },
  total: 100_000,
  entry_count: 2,
  ...more,
});

const paid = () => {
  invoice.summary = { ...invoice.summary, status: "paid", pending: 0, pending_count: 0, settled: 100_000 };
  invoice.payments = [payment("pago")];
};

beforeEach(() => {
  nextStatus = null;
  vi.restoreAllMocks();
  toast.dismiss();
  sent = [];
  accounts = [
    { id: "conta", name: "Conta Exemplo", version: 1 },
    { id: "outra", name: "Outra Conta", version: 1 },
  ];
  invoice = {
    card: { id: "azul", name: "Cartão Azul" },
    summary: {
      closing_on: january,
      due_on: "2026-01-12",
      status: "late",
      total: 100_000,
      pending: 100_000,
      pending_count: 2,
      settled: 0,
    },
    previous: { closing_on: "2025-12-05", due_on: "2025-12-12" },
    next: { closing_on: "2026-02-05", due_on: "2026-02-12" },
    entries: [entry("a", { installment: { number: 2, count: 12 } }), entry("b")],
    payments: [],
  };
  cards = [
    {
      id: "azul",
      name: "Cartão Azul",
      limit: 800_000,
      closing_day: 5,
      due_day: 12,
      used: 320_000,
      available: 480_000,
      invoice: invoice.summary,
    },
  ];
  place = {
    current: { closing_on: january, due_on: "2026-01-12" },
    previous: { closing_on: "2025-12-05", due_on: "2025-12-12" },
    next: { closing_on: "2026-02-05", due_on: "2026-02-12" },
  };
});

const record = (path: string, answer: () => void) => async ({ request }: { request: Request }) => {
  const text = await request.text();
  sent.push({ method: request.method, path, body: text ? JSON.parse(text) : null });
  answer();
  return HttpResponse.json({ data: {} });
};

function open(search = "?livro=empresa") {
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({ data: { id: "ana", workspace: { id: "w", role: "owner", permissions: ["finance:access"] } } }),
    ),
    http.get(base, () =>
      HttpResponse.json({
        data: [
          { id: "empresa", name: "Empresa Exemplo", kind: "business", version: 1, member_ids: null },
          { id: "pessoal", name: "Pessoal Exemplo", kind: "personal", version: 1, member_ids: null },
        ],
      }),
    ),
    http.get(`${inBook}/cards`, () => HttpResponse.json({ data: cards })),
    http.get(`${base}/pessoal/cards`, () => HttpResponse.json({ data: [] })),
    http.get(`${inBook}/catalog`, () =>
      HttpResponse.json({ data: { accounts, cards: [], categories: [], subcategories: [], ids_with_entries: [] } }),
    ),
    http.get(invoicePath, ({ params }) => {
      if (params.closing === january) return HttpResponse.json({ data: invoice });
      if (params.closing !== "2026-02-05") return refuse(404, "not_found");
      const summary = {
        closing_on: "2026-02-05",
        due_on: "2026-02-12",
        status: nextStatus,
        total: 0,
        pending: 0,
        pending_count: 0,
        settled: 0,
      };
      return HttpResponse.json({ data: { ...invoice, summary, entries: [], payments: [] } });
    }),
    http.get(`${inBook}/entries/:id/invoice`, () => HttpResponse.json({ data: place })),
  );
  render(
    <QueryClientProvider client={createQueryClient()}>
      <NuqsTestingAdapter searchParams={search} hasMemory>
        <CardsPage />
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
}

const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const title = (month: string) => screen.findByRole("heading", { name: `Cartão Azul · Fatura de ${month}` });
const openPayment = async () => {
  await press("Registrar pagamento");
  const sheet = await screen.findByRole("dialog", { name: "Registrar pagamento da fatura" });
  await within(sheet).findByLabelText("Conta bancária");
  return sheet;
};
const submit = (sheet: HTMLElement) =>
  userEvent.click(within(sheet).getByRole("button", { name: "Registrar pagamento" }));

it("leads to a new entry on the card of the invoice, after what there is to pay", async () => {
  open(view);
  const link = await screen.findByRole("link", { name: "Lançar no cartão" });
  expect(link).toHaveAttribute("href", "/financeiro/lancamentos?livro=empresa&origem=cartao-azul&novo=1");
  const pay = screen.getByRole("button", { name: "Registrar pagamento" });
  expect(pay.compareDocumentPosition(link)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
});

describe("cards", () => {
  it("shows the limit in sentences and the invoice to pay first", async () => {
    open("?livro=empresa&ano=2025&mes=3");
    const card = (await screen.findByRole("heading", { name: "Cartão Azul" })).closest("li")!;
    expect(card).toHaveTextContent(/Atrasada.*Fecha em 05\/01\/2026 · Vence em 12\/01\/2026.*Disponível R\$ 4\.800,00 de R\$ 8\.000,00/);
    expect(card).not.toHaveTextContent("Limite ultrapassado");
    expect(within(card).getByRole("link", { name: "Ver faturas de Cartão Azul" })).toHaveAttribute(
      "href",
      `/financeiro/cartoes?livro=empresa&ano=2025&mes=3&cartao=azul&fatura=${january}`,
    );
  });

  it("says when the limit is exceeded", async () => {
    cards[0] = { ...cards[0], used: 835_000, available: -35_000 };
    open();
    expect(await screen.findByText("Limite ultrapassado")).toBeInTheDocument();
    expect(screen.getByText(/^Disponível/)).toHaveTextContent("menos R$ 350,00");
  });

  it("explains days that not every month has", () => {
    expect(cardDays(28, 31)).toBe("Fecha dia 28 · Vence no dia 31 ou no último dia do mês");
  });

  it("leads to the settings when the book has no card", async () => {
    cards = [];
    open();
    expect(await screen.findByText("Nenhum cartão neste livro")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar cartão" })).toHaveAttribute(
      "href",
      "/financeiro/ajustes?livro=empresa&secao=cartoes",
    );
  });

  it("says when the cards cannot be loaded", async () => {
    open();
    server.use(http.get(`${inBook}/cards`, () => refuse(403, "forbidden")));
    expect(await screen.findByText("Não foi possível carregar os cartões.")).toBeInTheDocument();
  });

  it("shows an unknown card as not found", async () => {
    open("?livro=empresa&cartao=outro");
    expect(await screen.findByText("Cartão não encontrado")).toBeInTheDocument();
  });

  it("goes to the cards of another book and keeps the focus on the book", async () => {
    open(view);
    await title("janeiro de 2026");
    const picker = screen.getByRole("combobox", { name: "Livro" });
    await userEvent.selectOptions(picker, "pessoal");
    expect(await screen.findByText("Nenhum cartão neste livro")).toBeInTheDocument();
    expect(picker).toHaveFocus();
  });
});

describe("invoice", () => {
  it("says, before paying, what to do when the payment already came with the statement", async () => {
    open(view);
    expect(within(await openPayment()).getByText("Se este pagamento já entrou pela importação do extrato, mude antes o lançamento importado para Cancelado, em Lançamentos, para não contar duas vezes.")).toBeVisible();
  });

  it.each([
    ["row", true, "20/12/2025"],
    ["listitem", false, "20/12/2025 · Marketing · 2 de 12"],
  ])("lists the entries, one per %s, and does not take the focus when the page opens", async (role, wide, text) => {
    vi.spyOn(window, "matchMedia").mockImplementation(
      () => Object.assign(new EventTarget(), { matches: wide }) as unknown as MediaQueryList,
    );
    invoice.entries.push(entry("c", { status: "cancelled" }));
    open(view);
    expect(await title("janeiro de 2026")).not.toHaveFocus();
    expect(screen.getByText("Fecha em 05/01/2026 · Vence em 12/01/2026")).toBeInTheDocument();
    const rowOf = (name: string) =>
      screen.getAllByRole(role).find((row) => within(row).queryByRole("button", { name }));
    expect(rowOf("Compra a")).toHaveTextContent(text);
    expect(rowOf("Compra a")).toHaveTextContent("2 de 12");
    expect(within(screen.getByRole("button", { name: "Compra c" })).getByText("Compra c")).toHaveClass("line-through");
    expect(rowOf("Compra c")).toHaveTextContent("Cancelado");
  });

  it.each([false, true])("marks only the purchases that differ from the invoice (wide: %s)", async (wide) => {
    vi.spyOn(window, "matchMedia").mockImplementation(
      () => Object.assign(new EventTarget(), { matches: wide }) as unknown as MediaQueryList,
    );
    const statusOf = (name: string) =>
      within(screen.getByRole("button", { name }).closest<HTMLElement>("li, tr")!).queryByText(/^(Aguardando|Efetivado)$/);
    invoice.entries = [entry("a", { status: "settled" }), entry("b", { status: "pending", installment: null })];
    open(view);
    await screen.findByRole("button", { name: "Compra b" });
    expect(statusOf("Compra b")).not.toHaveClass("sr-only");
    if (wide) expect(statusOf("Compra a")).toHaveClass("sr-only");
    else expect(statusOf("Compra a")).not.toBeInTheDocument();
  });

  it("has no column that says the same of every purchase", async () => {
    vi.spyOn(window, "matchMedia").mockImplementation(
      () => Object.assign(new EventTarget(), { matches: true }) as unknown as MediaQueryList,
    );
    invoice.entries = [entry("a", { status: "pending", installment: null })];
    open(view);
    expect(await screen.findByRole("columnheader", { name: "Categoria" })).toBeInTheDocument();
    expect(screen.queryByRole("columnheader", { name: /Situação|Parcela/ })).not.toBeInTheDocument();
  });

  it("opens the invoice to pay first when the address has none or a wrong one", async () => {
    open("?livro=empresa&cartao=azul&fatura=2026-01");
    expect(await title("janeiro de 2026")).toBeInTheDocument();
  });

  it.each([
    ["open", "Depois do fechamento, o botão Registrar pagamento aparece aqui. "],
    // Closed without purchases: the API gives no status, and the button never comes.
    [null, ""],
  ] as const)("walks to the next invoice, without purchases and %s, and moves the focus to its title", async (status, promise) => {
    nextStatus = status;
    open(view);
    await press("Próxima fatura");
    await waitFor(async () => expect(await title("fevereiro de 2026")).toHaveFocus());
    expect(
      screen.getByText(
        `Nenhuma compra nesta fatura. Lance as compras em Lançar no cartão. ${promise}Se você já importou o pagamento como Gasto, não lance as compras de novo.`,
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar pagamento" })).not.toBeInTheDocument();
  });

  it("offers the current invoice when the address is not a closing date of the card", async () => {
    open("?livro=empresa&cartao=azul&fatura=2026-01-04");
    expect(await screen.findByText("Fatura não encontrada")).toBeInTheDocument();
    expect(screen.queryByText("Livro não encontrado")).not.toBeInTheDocument();
    await press("Ver a fatura atual");
    expect(await title("janeiro de 2026")).toBeInTheDocument();
  });

  it("says when the invoice cannot be loaded", async () => {
    open(view);
    server.use(http.get(invoicePath, () => refuse(403, "forbidden")));
    expect(await screen.findByText("Não foi possível carregar a fatura.")).toBeInTheDocument();
  });

  it("does not offer the payment of an open invoice", async () => {
    invoice.summary.status = "open";
    open(view);
    expect(
      await screen.findByText("Você pode registrar o pagamento depois do fechamento, em 05/01/2026."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar pagamento" })).not.toBeInTheDocument();
  });
});

describe("payment", () => {
  it("checks the form and pays the whole invoice with one action after a lost answer", async () => {
    open(view);
    const bodies: Schemas["PayInvoiceBody"][] = [];
    server.use(
      http.post(`${invoicePath}/payments`, async ({ request }) => {
        bodies.push((await request.json()) as Schemas["PayInvoiceBody"]);
        if (bodies.length === 1) return HttpResponse.error();
        paid();
        return HttpResponse.json({ data: payment("pago") }, { status: 201 });
      }),
    );
    const sheet = await openPayment();
    expect(sheet).toHaveTextContent("Os 2 lançamentos desta fatura passam para Efetivado.");
    expect(within(sheet).queryByRole("textbox")).not.toBeInTheDocument();
    fireEvent.change(within(sheet).getByLabelText("Data do pagamento"), { target: { value: "2199-01-01" } });
    await submit(sheet);
    expect(await within(sheet).findByText("Escolha uma conta bancária.")).toBeInTheDocument();
    expect(within(sheet).getByText("Informe a data em que a fatura foi paga, até hoje.")).toBeInTheDocument();
    await userEvent.selectOptions(within(sheet).getByLabelText("Conta bancária"), "conta");
    fireEvent.change(within(sheet).getByLabelText("Data do pagamento"), { target: { value: "2026-01-11" } });
    await submit(sheet);
    expect(await within(sheet).findByText(saveUnanswered)).toBeInTheDocument();
    await submit(sheet);
    expect(await screen.findByText("Fatura paga. 2 lançamentos efetivados.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByText("Paga em 11/01/2026 pela conta Conta Exemplo.")).toBeInTheDocument();
    expect(await title("janeiro de 2026")).toHaveFocus();
    expect(bodies).toHaveLength(2);
    expect(bodies[0]).toMatchObject({ total: 100_000, account: "conta", date: "2026-01-11" });
    expect(bodies[1]).toEqual(bodies[0]);
  });

  it("stays open with the new total when the invoice changed", async () => {
    accounts = [accounts[0]];
    open(view);
    const totals: number[] = [];
    const message = "A fatura mudou. O total agora é R$ 1.250,00. Confira antes de registrar.";
    server.use(
      http.post(`${invoicePath}/payments`, async ({ request }) => {
        totals.push(((await request.json()) as Schemas["PayInvoiceBody"]).total);
        if (totals.length > 1) return HttpResponse.json({ data: payment("pago") }, { status: 201 });
        invoice.summary = { ...invoice.summary, total: 125_000, pending: 125_000, pending_count: 3 };
        return refuse(409, "refused", message);
      }),
    );
    const sheet = await openPayment();
    expect(within(sheet).getByLabelText("Conta bancária")).toHaveValue("conta");
    await submit(sheet);
    expect(await within(sheet).findByText(message)).toBeInTheDocument();
    expect(within(sheet).getByText("R$ 1.250,00")).toBeInTheDocument();
    expect(sheet).toHaveTextContent("Os 3 lançamentos desta fatura");
    await submit(sheet);
    await waitFor(() => expect(totals).toEqual([100_000, 125_000]));
  });

  it("keeps the message in sight when someone else paid first", async () => {
    accounts = [accounts[0]];
    open(view);
    server.use(
      http.post(`${invoicePath}/payments`, () => {
        paid();
        return refuse(409, "refused", "Esta fatura não tem nada a pagar.");
      }),
    );
    const sheet = await openPayment();
    await submit(sheet);
    expect(await within(sheet).findByText("Esta fatura não tem nada a pagar.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText(/^Paga em/)).toBeInTheDocument());
    expect(sheet).toBeInTheDocument();
  });

  it("covers only what entered after the first payment", async () => {
    invoice.summary = { ...invoice.summary, total: 134_000, pending: 9_000, pending_count: 1, settled: 125_000 };
    invoice.payments = [
      payment("primeiro", { total: 100_000 }),
      payment("segundo", { total: 25_000, entry_count: 1 }),
    ];
    open(view);
    expect((await screen.findByText(/a pagar de/)).closest("p")).toHaveTextContent(
      "R$ 90,00 a pagar de R$ 1.340,00. O restante já foi pago.",
    );
    expect(screen.getByRole("button", { name: "Desfazer pagamento de R$ 1.000,00 em 11/01/2026" })).toBeInTheDocument();
    await press("Desfazer pagamento de R$ 250,00 em 11/01/2026");
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("Pagamento de R$ 250,00 em 11/01/2026. O lançamento deste pagamento volta");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    const sheet = await openPayment();
    expect(sheet).toHaveTextContent("O 1 lançamento que falta passa para Efetivado.");
    expect(sheet).toHaveTextContent(
      "O pagamento é sempre de tudo o que falta. Pagou menos? Registre assim mesmo e, depois, cadastre em Dívidas o que faltou pagar.",
    );
  });

  it("asks for a bank account when the book has none", async () => {
    accounts = [];
    open(view);
    await press("Registrar pagamento");
    const sheet = await screen.findByRole("dialog");
    expect(await within(sheet).findByText(/Cadastre uma conta bancária/)).toBeInTheDocument();
    expect(within(sheet).queryByRole("button", { name: "Registrar pagamento" })).not.toBeInTheDocument();
  });
});

describe("an address without the date of the invoice", () => {
  const next = { closing_on: "2026-02-05", due_on: "2026-02-12", status: "open" as const };
  const openAndPay = async (answer: () => Response) => {
    accounts = [accounts[0]];
    open("?livro=empresa&cartao=azul");
    server.use(
      http.post(`${invoicePath}/payments`, () => {
        paid();
        cards = [{ ...cards[0], invoice: { ...invoice.summary, ...next } }];
        return answer();
      }),
    );
    expect(await title("janeiro de 2026")).not.toHaveFocus();
    const sheet = await openPayment();
    await submit(sheet);
    await delay(500);
    return sheet;
  };

  it("stays on the invoice that was paid", async () => {
    const notice = vi.spyOn(toast, "success");
    await openAndPay(() => HttpResponse.json({ data: payment("pago") }, { status: 201 }));
    expect(await screen.findByText(/^Paga em/)).toBeInTheDocument();
    expect(await title("janeiro de 2026")).toBeInTheDocument();
    expect(notice).toHaveBeenCalledExactlyOnceWith(expect.stringMatching(/^Fatura paga/), expect.objectContaining({ duration: 10_000 }));
    await press("Paguei menos");
    expect(push).toHaveBeenCalledWith("/financeiro/dividas?livro=empresa");
  });

  it("keeps the message when someone else paid first", async () => {
    const sheet = await openAndPay(() => refuse(409, "refused", "Esta fatura não tem nada a pagar."));
    await waitFor(() => expect(screen.getByText(/^Paga em/)).toBeInTheDocument());
    expect(within(sheet).getByText("Esta fatura não tem nada a pagar.")).toBeInTheDocument();
  });
});

describe("undoing a payment", () => {
  const confirm = async () => {
    await press("Desfazer pagamento");
    const dialog = await screen.findByRole("alertdialog", { name: "Desfazer o pagamento?" });
    expect(dialog).toHaveTextContent("Os 2 lançamentos deste pagamento voltam para Aguardando");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer pagamento" }));
  };

  it("confirms, undoes and leaves the focus on the title", async () => {
    const pending = invoice.summary;
    paid();
    open(view);
    server.use(
      http.delete(
        `${inBook}/cards/azul/invoice-payments/pago`,
        record("pago", () => {
          invoice.summary = pending;
          invoice.payments = [];
        }),
      ),
    );
    await confirm();
    expect(await screen.findByText("Pagamento desfeito.")).toBeInTheDocument();
    expect(sent).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Registrar pagamento" })).toBeInTheDocument();
    await waitFor(async () => expect(await title("janeiro de 2026")).toHaveFocus());
  });

  it("says when someone else had already undone it", async () => {
    const pending = invoice.summary;
    paid();
    open(view);
    server.use(
      http.delete(`${inBook}/cards/azul/invoice-payments/pago`, () => {
        invoice.summary = pending;
        invoice.payments = [];
        return refuse(404, "not_found");
      }),
    );
    await confirm();
    expect(await screen.findByText("Não encontramos este registro. Ele pode já ter sido removido ou ter saído da sua lista.")).toBeInTheDocument();
    await waitFor(async () => expect(await title("janeiro de 2026")).toHaveFocus());
  });

  it("never says that it failed when the answer was lost, until the next answer", async () => {
    paid();
    open(view);
    let isLost = true;
    server.use(http.delete(`${inBook}/cards/azul/invoice-payments/pago`, () => (isLost ? refuse(500, "internal") : refuse(404, "not_found"))));
    await confirm();
    const doubt = "Não deu para confirmar se o pagamento da fatura de janeiro de 2026 (Cartão Azul) foi desfeito. Confira na fatura antes de repetir.";
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    expect(screen.queryByText(/^Não foi possível concluir/)).not.toBeInTheDocument();
    isLost = false;
    await waitFor(() => expect(screen.getByRole("button", { name: "Desfazer pagamento" })).toHaveAttribute("aria-disabled", "false"));
    await confirm();
    await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
  });

  it("still says that it may have been undone when the next try is refused because it changed", async () => {
    paid();
    open(view);
    let answers = 0;
    server.use(
      http.delete(`${inBook}/cards/azul/invoice-payments/pago`, () => (++answers === 1 ? refuse(500, "internal") : refuse(409, "conflict"))),
    );
    for (const times of [1, 2]) {
      await confirm();
      await waitFor(() => expect(answers).toBe(times));
      await waitFor(() => expect(screen.getByRole("button", { name: "Desfazer pagamento" })).toHaveAttribute("aria-disabled", "false"));
    }
    expect(await screen.findByText(/^Não deu para confirmar se o pagamento da fatura de janeiro de 2026 /)).toBeInTheDocument();
    expect(screen.queryByText(/não foi salva/)).not.toBeInTheDocument();
  });

  it("says why it was refused", async () => {
    paid();
    open(view);
    server.use(http.delete(`${inBook}/cards/azul/invoice-payments/pago`, () => refuse(409, "refused", "Este cartão foi excluído.")));
    await confirm();
    expect(await screen.findByText("Este cartão foi excluído.")).toBeInTheDocument();
  });
});

describe("moving an entry", () => {
  it("says it was refused also after the sheet was closed", async () => {
    open(view);
    server.use(
      http.put(`${inBook}/entries/a/invoice`, async () => {
        await delay(300);
        return refuse(409, "refused", "Este cartão foi excluído.");
      }),
    );
    await press("Compra a");
    await press("Mover para a próxima fatura");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Este cartão foi excluído.")).toBeInTheDocument();
  });

  it("never says that it failed when the answer was lost, in the sheet and after it", async () => {
    open(view);
    let wait = 0;
    server.use(http.put(`${inBook}/entries/a/invoice`, async () => {
      await delay(wait);
      return refuse(500, "internal");
    }));
    const doubt = "Não deu para confirmar se o lançamento mudou para a fatura de fevereiro de 2026. Confira a fatura dele antes de repetir.";
    await press("Compra a");
    await press("Mover para a próxima fatura");
    expect(await within(screen.getByRole("dialog")).findByText(doubt)).toBeInTheDocument();
    wait = 300;
    await press("Mover para a próxima fatura");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText(doubt)).toBeInTheDocument();
  });

  it("moves it to the next invoice and leaves the focus on the title", async () => {
    open(view);
    server.use(
      http.put(
        `${inBook}/entries/a/invoice`,
        record("a", () => {
          invoice.entries = [entry("b")];
        }),
      ),
    );
    await press("Compra a");
    expect(await screen.findByRole("button", { name: "Mover para a fatura anterior" })).toBeInTheDocument();
    await press("Mover para a próxima fatura");
    expect(await screen.findByText("Movido para a fatura de fevereiro de 2026.")).toBeInTheDocument();
    expect(sent).toEqual([{ method: "PUT", path: "a", body: { closing_on: "2026-02-05" } }]);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Compra a" })).not.toBeInTheDocument());
    await waitFor(async () => expect(await title("janeiro de 2026")).toHaveFocus());
  });

  it("keeps the sheet open with the reason when it is refused", async () => {
    open(view);
    server.use(http.put(`${inBook}/entries/a/invoice`, () => refuse(409, "conflict")));
    await press("Compra a");
    await press("Mover para a próxima fatura");
    expect(await within(screen.getByRole("dialog")).findByText(/Sua alteração não foi salva/)).toBeInTheDocument();
  });

  it.each([
    [{ invoice_payment_id: "pago" }, "Esta fatura está paga. Desfaça o pagamento para alterar."],
    [{ has_hidden_side: true }, "Só quem tem acesso aos dois livros pode alterar."],
  ])("explains why %o cannot move", async (more, text) => {
    invoice.entries = [entry("a", more)];
    place = { current: place.current, previous: null, next: null };
    open(view);
    await press("Compra a");
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Mover/ })).not.toBeInTheDocument();
  });
});
