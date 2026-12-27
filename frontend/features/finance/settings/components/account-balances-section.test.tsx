import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { businessDate, formatDay } from "@/components/shared/business-date";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { SettingsPage } from "./settings-page";

type Schemas = components["schemas"];

vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro/ajustes",
  useSearchParams: () => new URLSearchParams(),
  useRouter: () => ({ replace: vi.fn() }),
}));

const inBook = "*/api/finance/books/empresa";
const today = businessDate();
const conta = { id: "conta", name: "Conta Exemplo" };
const poupanca = { id: "poupanca", name: "Poupança Exemplo" };

const entry: Schemas["EntryDto"] = {
  id: "aluguel",
  version: 1,
  date: "2026-01-12",
  description: "Aluguel da sala",
  group: "expense",
  category: { id: "gastos", name: "Gastos" },
  payment_method: "pix",
  amount: 5_000,
  status: "settled",
  frequency: "once",
  origin: "manual",
  is_linked: false,
  has_hidden_side: false,
};

const matching: Schemas["AccountBalanceCheckDto"] = {
  base: { date: "2026-01-10", amount: 100_000, version: 1 },
  date: today,
  stated: 123_456,
  expected: 123_456,
  difference: 0,
  entries_in: 23_456,
  entries_out: 0,
  invoices: 0,
  moves_in: 0,
  moves_out: 0,
  entries: [],
  entries_total: 0,
};

let accounts: Schemas["AccountWithBalanceDto"][];
let moves: Schemas["AccountMoveDto"][];
let check: Schemas["AccountBalanceCheckDto"];
let sent: { method: string; path: string; body?: unknown }[];

const refuse = (status: number, code: string, message = "Recusado", field: string | null = null) =>
  HttpResponse.json({ error: { code, message, field } }, { status });

beforeEach(() => {
  sent = [];
  accounts = [
    {
      account: conta,
      current: 123_456,
      changed_before: 0,
      balances: [
        { date: "2026-01-10", amount: 100_000, version: 1 },
        { date: "2025-12-31", amount: -500, version: 3 },
      ],
    },
    { account: poupanca, current: null, changed_before: 0, balances: [] },
  ];
  moves = [];
  check = matching;
});

const record = async ({ request }: { request: Request }) => {
  const { pathname, search } = new URL(request.url);
  const path = pathname.split("/empresa/")[1] + search;
  const text = await request.text();
  sent.push({ method: request.method, path, ...(text && { body: JSON.parse(text) }) });
  return HttpResponse.json(
    { data: { id: "movida", date: today, amount: 1, version: 1, sender: conta, receiver: poupanca } },
    { status: request.method === "POST" ? 201 : 200 },
  );
};

function open(isOn = true) {
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({
        data: {
          id: "ana",
          workspace: { id: "w", role: "owner", permissions: ["finance:access", "finance:manage"] },
          ...(isOn && { account_balances_enabled: true }),
        },
      }),
    ),
    http.get("*/api/finance/books", () =>
      HttpResponse.json({
        data: [{ id: "empresa", name: "Empresa Exemplo", kind: "business", version: 3, member_ids: [] }],
      }),
    ),
    http.get(`${inBook}/account-balances`, () => HttpResponse.json({ data: accounts })),
    http.get(`${inBook}/account-moves`, () =>
      HttpResponse.json({ data: moves, meta: { page: 1, per_page: 20, total: moves.length } }),
    ),
    http.get(`${inBook}/accounts/:id/balance-check`, ({ request }) => {
      sent.push({ method: "GET", path: new URL(request.url).search });
      return HttpResponse.json({ data: check });
    }),
    http.put(`${inBook}/accounts/:id/balances/:date`, record),
    http.delete(`${inBook}/accounts/:id/balances/:date`, record),
    http.post(`${inBook}/account-moves`, record),
    http.delete(`${inBook}/account-moves/:id`, record),
  );
  render(
    <QueryClientProvider client={createQueryClient()}>
      <NuqsTestingAdapter searchParams="?secao=saldo-das-contas&livro=empresa" hasMemory>
        <SettingsPage />
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
}

const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));
const sheet = (name: string) => screen.findByRole("dialog", { name });
const type = async (label: string, value: string) => {
  const field = await screen.findByLabelText(label);
  await userEvent.clear(field);
  await userEvent.type(field, value);
};
const amountLabel = "Saldo no banco no fim do dia, em reais";

describe("AccountBalancesSection", () => {
  it("does not exist while it is off", async () => {
    open(false);
    const list = await screen.findByRole("navigation", { name: "Ajustes do financeiro" });
    await waitFor(() => expect(within(list).getAllByRole("link")).toHaveLength(5));
    expect(screen.queryByText("Saldo das contas")).not.toBeInTheDocument();
  });

  it("shows no number for an account without a typed balance, and no total", async () => {
    open();
    expect(await screen.findByText("Banco em 10/01/2026:", { exact: false })).toHaveTextContent("R$ 1.000,00");
    expect(screen.getByText("hoje", { exact: false, selector: "p.text-lg" })).toHaveTextContent("R$ 1.234,56 hoje");
    expect(screen.getByText("Informe o saldo para começar.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Conferir saldo de Poupança Exemplo" })).not.toBeInTheDocument();
    expect(screen.queryByText("Entre as suas contas")).not.toBeInTheDocument();
  });

  it("tells what was changed behind the balance", async () => {
    accounts[0].changed_before = 2;
    open();
    expect(
      await screen.findByText(
        "2 lançamentos, faturas ou movimentações até 10/01/2026 foram feitos ou mudados depois que você informou o saldo. Eles não entram na conta. Se algum aconteceu depois de você olhar o banco, informe o saldo de novo.",
      ),
    ).toBeInTheDocument();
  });

  it("types a negative balance of today", async () => {
    open();
    await press("Informar saldo de Conta Exemplo");
    await sheet("Saldo de Conta Exemplo");
    expect(screen.getByLabelText("Dia")).toHaveValue(today);
    await type(amountLabel, "12,34");
    await userEvent.click(screen.getByRole("radio", { name: "Negativo" }));
    await press("Salvar");
    expect(await screen.findByText("Saldo salvo.")).toBeInTheDocument();
    expect(sent).toEqual([
      { method: "PUT", path: `accounts/conta/balances/${today}`, body: { amount: -1_234, version: null } },
    ]);
  });

  it("does not type a day twice, and changes or removes it with its version", async () => {
    accounts[0].balances[0].date = today;
    open();
    await press("Informar saldo de Conta Exemplo");
    await type(amountLabel, "1,00");
    await press("Salvar");
    expect(await screen.findByText("O saldo deste dia já foi informado. Use Alterar na lista.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await press("Cancelar");
    await press("Descartar");

    await press("Saldos informados de Conta Exemplo Último em " + formatDay(today));
    await press("Alterar saldo de Conta Exemplo em 31/12/2025");
    await sheet("Saldo de Conta Exemplo");
    expect(screen.getByText("Dia: 31/12/2025")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Negativo" })).toBeChecked();
    await press("Excluir");
    expect(await screen.findByText("Excluir o saldo de 31/12/2025?")).toBeInTheDocument();
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Excluir" }));
    expect(await screen.findByText("Saldo excluído.")).toBeInTheDocument();
    expect(sent).toEqual([{ method: "DELETE", path: "accounts/conta/balances/2025-12-31?version=3" }]);
  });

  it("says that it matches, with the focus there, and offers nothing else", async () => {
    open();
    await press("Conferir saldo de Conta Exemplo");
    await type(amountLabel, "1.234,56");
    await press("Conferir");
    expect(await screen.findByText("Bate com o banco.")).toHaveFocus();
    expect(sent).toEqual([{ method: "GET", path: `?date=${today}&amount=123456` }]);
    expect(screen.queryByRole("button", { name: "Usar o saldo do banco" })).not.toBeInTheDocument();
  });

  it("shows what may explain a difference, and only the person saves the balance of the bank", async () => {
    check = {
      ...matching,
      stated: 118_456,
      difference: -5_000,
      entries: [
        { reason: "without_account", matches_difference: true, is_removed: false, entry },
        {
          reason: "changed_before",
          matches_difference: false,
          is_removed: true,
          entry: { ...entry, id: "excluido", description: "Taxa antiga" },
        },
      ],
      entries_total: 73,
    };
    open();
    await press("Conferir saldo de Conta Exemplo");
    await type(amountLabel, "1.184,56");
    await press("Conferir");
    expect(await screen.findByText("O banco tem R$ 50,00 a menos que o Imobflix.")).toHaveFocus();
    expect(screen.getByRole("link", { name: "Aluguel da sala" })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos?livro=empresa&ano=2026&mes=1&lancamento=aluguel",
    );
    expect(screen.getByText("Mesmo valor da diferença")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Taxa antiga" })).not.toBeInTheDocument();
    expect(screen.getByText("Mostrando 2 de 73 lançamentos.")).toBeInTheDocument();
    expect(sent.filter(({ method }) => method !== "GET")).toEqual([]);

    await press("Usar o saldo do banco");
    expect(await screen.findByText("Saldo salvo.")).toBeInTheDocument();
    expect(sent.at(-1)).toEqual({
      method: "PUT",
      path: `accounts/conta/balances/${today}`,
      body: { amount: 118_456, version: null },
    });
  });

  it("does not promise a new balance of today when a newer one was typed", async () => {
    check = { ...matching, date: "2026-01-05", stated: 1, difference: -5_000 };
    open();
    await press("Conferir saldo de Conta Exemplo");
    await type(amountLabel, "0,01");
    await press("Conferir");
    expect(await screen.findByRole("button", { name: "Usar o saldo do banco" })).toHaveAccessibleDescription(
      "O saldo de hoje não muda: ele começa no que você informou em 10/01/2026. A diferença continua sem explicação.",
    );
  });

  it("says on the day that an older one, out of the list, was already typed", async () => {
    open();
    const message = "Este dia já tem outro saldo informado. Escolha outro dia.";
    server.use(http.put(`${inBook}/accounts/:id/balances/:date`, () => refuse(422, "validation", message, "date")));
    await press("Informar saldo de Conta Exemplo");
    await type(amountLabel, "1,00");
    await press("Salvar");
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.getByLabelText("Dia")).toHaveAccessibleDescription(message);
  });

  it("puts a refusal of the day beside the field", async () => {
    open();
    const message = "Para conferir este dia, informe antes o saldo de um dia anterior.";
    server.use(
      http.get(`${inBook}/accounts/:id/balance-check`, () => refuse(422, "validation", message, "date")),
    );
    await press("Conferir saldo de Conta Exemplo");
    await type(amountLabel, "1,00");
    await press("Conferir");
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.getByLabelText("Dia")).toHaveAccessibleDescription(message);
  });

  it("records a movement once after a lost answer", async () => {
    open();
    const bodies: Schemas["RegisterAccountMoveBody"][] = [];
    server.use(
      http.post(`${inBook}/account-moves`, async ({ request }) => {
        bodies.push((await request.json()) as Schemas["RegisterAccountMoveBody"]);
        if (bodies.length === 1) return HttpResponse.error();
        return HttpResponse.json(
          { data: { id: "movida", date: today, amount: 30_000, sender: conta, receiver: poupanca } },
          { status: 201 },
        );
      }),
    );
    await press("Movimentar entre contas");
    await sheet("Movimentar entre contas");
    const twice = "Se os extratos das duas contas já foram importados com este valor, não registre de novo.";
    expect(screen.getByText(twice)).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("Sai de"), "conta");
    await userEvent.selectOptions(screen.getByLabelText("Entra em"), "conta");
    await type("Valor em reais", "300,00");
    await press("Salvar");
    expect(await screen.findByText("Escolha duas contas diferentes.")).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("Entra em"), "poupanca");
    await press("Salvar");
    await waitFor(() => expect(bodies).toHaveLength(1));
    await screen.findByRole("button", { name: "Salvar" });
    await press("Salvar");
    expect(await screen.findByText("Movimentação salva.")).toBeInTheDocument();
    expect(bodies[0]).toMatchObject({ sender: "conta", receiver: "poupanca", date: today, amount: 30_000 });
    expect(bodies[1]).toEqual(bodies[0]);
  });

  it("says that a movement on the day of the typed balance changes no number", async () => {
    accounts[0].balances[0].date = today;
    open();
    await press("Movimentar entre contas");
    await userEvent.selectOptions(await screen.findByLabelText("Sai de"), "conta");
    await userEvent.selectOptions(screen.getByLabelText("Entra em"), "poupanca");
    await type("Valor em reais", "300,00");
    await press("Salvar");
    const said =
      "Movimentação salva. O saldo de Conta Exemplo não muda, porque o que você informou já conta este dia.";
    expect(await screen.findByText(said)).toBeInTheDocument();
  });

  it("lists the movements and removes one", async () => {
    moves = [{ id: "movida", date: "2026-01-12", amount: 30_000, sender: conta, receiver: poupanca }];
    open();
    await press("Excluir Conta Exemplo para Poupança Exemplo, 12/01/2026");
    expect(await screen.findByText(
        "O saldo de cada conta só muda se o dia dela for depois do último saldo que você informou. Nenhum lançamento é alterado.",
      )).toBeInTheDocument();
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Excluir" }));
    expect(await screen.findByText("Movimentação excluída.")).toBeInTheDocument();
    expect(sent).toEqual([{ method: "DELETE", path: "account-moves/movida" }]);
  });

  it("sends who has no account to create one", async () => {
    accounts = [];
    open();
    expect(await screen.findByRole("link", { name: "Ir para contas bancárias" })).toHaveAttribute(
      "href",
      "/financeiro/ajustes?livro=empresa&secao=contas",
    );
  });
});
