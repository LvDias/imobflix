import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { freezePage } from "@/components/shared/freeze-page";
import { saveUnconfirmed } from "../../shared/messages";
import {
  account,
  atWidth,
  card,
  choose,
  contributions,
  entryOf,
  marketing,
  openEntries,
  people,
  press,
  proLabore,
  sales,
  resetScene,
  scene,
  type,
} from "../test-scene";

const push = vi.fn();
vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro/lancamentos",
  useSearchParams: () => new URLSearchParams(),
  useRouter: () => ({ push }),
}));

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  vi.restoreAllMocks();
  atWidth(false);
  push.mockReset();
  resetScene();
  return () => vi.useRealTimers();
});

const today = "2026-12-22";
const thisMonth = "?livro=empresa&ano=2026&mes=12";
const newEntry = `${thisMonth}&novo=1`;

const fillQuick = async () => {
  await type("Valor em reais", "1234,5");
  await type("Descrição", "Anúncio");
  await choose("Categoria", "Marketing");
};

describe("an expense of every month", () => {
  const link = () => screen.findByRole("link", { name: "Cobranças" });
  const unfold = () => press(/^Mais detalhes/);

  it("leads to Cobranças", async () => {
    openEntries(newEntry);
    await unfold();
    expect(await link()).toHaveAttribute("href", "/financeiro/avisos?livro=empresa&ano=2026&mes=12");
    await userEvent.click(await link());
    await waitFor(() => expect(push).toHaveBeenCalledExactlyOnceWith("/financeiro/avisos?livro=empresa&ano=2026&mes=12"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("asks first when something was typed", async () => {
    openEntries(newEntry);
    await type("Descrição", "Aluguel");
    await unfold();
    await userEvent.click(await link());
    await press("Continuar editando");
    expect(screen.getByLabelText("Descrição")).toHaveValue("Aluguel");
    expect(push).not.toHaveBeenCalled();
    await userEvent.click(await link());
    await press("Descartar");
    await waitFor(() => expect(push).toHaveBeenCalledOnce());
  });
});

describe("quick entry", () => {
  it("asks only for amount, description and category, with the rest filled", async () => {
    localStorage.setItem("finance:last-account:empresa", account);
    openEntries(newEntry);
    await waitFor(() => expect(screen.getByLabelText("Valor em reais")).toHaveFocus());
    expect(screen.getByRole("button", { name: /Hoje · Banco Exemplo · Efetivado/ })).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByLabelText("Data")).not.toBeVisible();
    await fillQuick();
    await userEvent.type(screen.getByLabelText("Descrição"), "{Enter}");
    expect(await screen.findByText("Lançamento salvo.")).toBeInTheDocument();
    expect(scene.sent).toEqual([
      {
        method: "POST",
        path: "books/empresa/entries",
        query: "",
        body: {
          action_id: expect.any(String),
          amount: 123_450,
          description: "Anúncio",
          category: marketing,
          subcategory: null,
          date: today,
          status: "settled",
          payment_method: "pix",
          account,
          card: null,
          frequency: "once",
          installments: null,
          note: null,
        },
      },
    ]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("saves once and closes where the browser blocks localStorage, without an account to suggest", async () => {
    const blocked = (key: string) => {
      if (key.startsWith("finance:")) throw new DOMException("Denied", "SecurityError");
      return null;
    };
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(blocked);
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(blocked);
    openEntries(newEntry);
    await fillQuick();
    await press("Salvar");
    expect(await screen.findByText("Lançamento salvo.")).toBeInTheDocument();
    expect(scene.sent).toHaveLength(1);
    expect(scene.sent[0].body).toMatchObject({ account: null });
  });

  it("repeats the action id after a failure and gives another for the next entry", async () => {
    openEntries(newEntry);
    await fillQuick();
    scene.refusal = { status: 500, code: "internal", message: "x" };
    await press("Salvar e lançar outro");
    expect(await screen.findByText(saveUnconfirmed)).toBeInTheDocument();
    scene.refusal = undefined;
    await press("Salvar e lançar outro");
    await waitFor(() => expect(screen.getByLabelText("Descrição")).toHaveValue(""));
    expect(screen.getByLabelText("Valor em reais")).toHaveFocus();
    await fillQuick();
    await press("Salvar");
    await waitFor(() => expect(scene.sent).toHaveLength(3));
    const [first, second, third] = scene.sent.map(({ body }) => body?.action_id);
    expect(second).toBe(first);
    expect(third).not.toBe(first);
  });

  it("says that a lost answer may have been saved, and reads the list again behind the sheet", async () => {
    openEntries(newEntry);
    await fillQuick();
    // The API saves it, and the answer gets lost.
    scene.refusal = { status: 502, code: "bad_gateway", message: "x" };
    scene.entries = [entryOf("Chegou"), ...scene.entries];
    const amount = (screen.getByLabelText("Valor em reais") as HTMLInputElement).value;
    await press("Salvar");
    const alert = (await screen.findByText(saveUnconfirmed)).closest("[data-slot=save-failure]");
    await waitFor(() => expect(screen.getAllByText("Lançamento Chegou")).not.toHaveLength(0));
    expect(alert).toBeInTheDocument();
    expect(alert).toHaveFocus();
    expect(screen.getByLabelText("Valor em reais")).toHaveValue(amount);
    expect(screen.getByLabelText("Descrição")).not.toHaveValue("");

    await press("Cancelar");
    await press("Descartar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getAllByText("Lançamento Chegou")[0]).toBeVisible();
    expect(scene.sent).toHaveLength(1);
  });

  it("keeps the reason of a busy server, which saved nothing", async () => {
    openEntries(newEntry);
    await fillQuick();
    scene.refusal = { status: 503, code: "server_busy", message: "Muitos envios ao mesmo tempo." };
    await press("Salvar");
    expect(await screen.findByText("Muitos envios ao mesmo tempo.")).toBeInTheDocument();
    expect(screen.queryByText(saveUnconfirmed)).not.toBeInTheDocument();
  });

  it("opens the folded fields when one of them is refused and puts the focus there", async () => {
    localStorage.setItem("finance:last-account:empresa", account);
    openEntries(newEntry);
    await fillQuick();
    scene.refusal = { status: 422, code: "validation", message: "Escolha uma opção deste livro.", field: "account" };
    await press("Salvar");
    expect(await screen.findByText("Escolha uma opção deste livro.")).toBeInTheDocument();
    expect(screen.getByLabelText("Conta ou cartão")).toHaveFocus();
  });

  it("on a card waits for the invoice and sends the method with it", async () => {
    openEntries(newEntry);
    await fillQuick();
    await press(/Mudar/);
    await choose("Conta ou cartão", "Cartão Azul");
    expect(screen.queryByRole("radio", { name: "Efetivado" })).not.toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Aguardando" })).toBeChecked();
    expect(screen.queryByLabelText("Forma")).not.toBeInTheDocument();
    await press("Salvar");
    await waitFor(() => expect(scene.sent).toHaveLength(1));
    expect(scene.sent[0].body).toMatchObject({ card, account: null, payment_method: "credit_card", status: "pending" });
  });

  it("changing the type clears category and card, and says so", async () => {
    openEntries(newEntry);
    await fillQuick();
    await press(/Mudar/);
    await choose("Conta ou cartão", "Cartão Azul");
    await userEvent.click(screen.getByRole("radio", { name: "Receita" }));
    expect(screen.getByLabelText("Categoria")).toHaveValue("");
    expect(screen.getByLabelText("Conta ou cartão")).toHaveValue("");
    expect(screen.getByText("Escolha a categoria de novo. Conta ou cartão voltou para Sem conta.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Resgate" }));
    expect(screen.getByText(/Informe só o valor que você tinha investido/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar em Ajustes" })).toHaveAttribute(
      "href",
      "/financeiro/ajustes?livro=empresa&ano=2026&mes=12&secao=categorias",
    );
  });

  it("splits in installments and shows how they will be", async () => {
    openEntries(newEntry);
    await type("Valor em reais", "100");
    await type("Descrição", "Curso");
    await choose("Categoria", "Marketing");
    await press(/^Mais detalhes/);
    await userEvent.click(screen.getByRole("checkbox", { name: "Parcelar" }));
    await type("Número de parcelas", "3");
    expect(screen.getByLabelText("Valor total em reais")).toHaveValue("100,00");
    expect(screen.getByText(/^3 parcelas: a 1ª de R\$ 33,34 e as outras de R\$ 33,33\./)).toBeInTheDocument();
    await press("Salvar");
    await waitFor(() => expect(scene.sent[0]?.body).toMatchObject({ amount: 10_000, installments: 3 }));
  });

  it.each([false, true])("says in the closed details what they have, and opens them for a refused one (wide: %s)", async (wide) => {
    atWidth(wide);
    openEntries(newEntry);
    // The filters of the page have fields with the same names.
    const sheet = within(await screen.findByRole("dialog", { name: "Novo lançamento" }));
    const fill = async (label: string, value: string) => {
      const field = await sheet.findByLabelText(label);
      await userEvent.clear(field);
      await userEvent.type(field, value);
    };
    const pick = async (label: string, option: string) => userEvent.selectOptions(await sheet.findByLabelText(label), option);
    await fill("Valor em reais", "1234,5");
    await fill("Descrição", "Anúncio");
    await pick("Categoria", "Marketing");
    // On the computer the account and the date are always in sight.
    const source = await sheet.findByRole("combobox", { name: "Conta ou cartão", hidden: true });
    if (wide) expect(source).toBeVisible();
    else expect(source).not.toBeVisible();
    expect(sheet.queryAllByRole("button", { name: /Mudar$/ })).toHaveLength(wide ? 0 : 1);
    const details = sheet.getByRole("button", { name: /^Mais detalhes/ });
    expect(details).toHaveTextContent(/^Mais detalhesPix$/);
    await userEvent.click(details);
    await pick("Forma", "Boleto");
    await pick("Periodicidade (opcional)", "Mensal");
    await fill("Observação (opcional)", "Conferido");
    await userEvent.click(sheet.getByRole("checkbox", { name: "Parcelar" }));
    await fill("Número de parcelas", "1");
    await userEvent.click(details);
    expect(sheet.getByLabelText("Forma")).not.toBeVisible();
    // The still copy of the page, when the account changes in another tab.
    const note = freezePage().copies.map((copy) => copy.querySelector("textarea")).find(Boolean)!;
    expect(note).toHaveValue("Conferido");
    expect(note.closest("[hidden]")).toBeNull();
    expect(details).toHaveTextContent(/^Mais detalhesBoleto · Mensal · com observação$/);
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sheet.getByLabelText("Número de parcelas")).toHaveFocus());
    expect(details).toHaveAttribute("aria-expanded", "true");
    expect(scene.sent).toEqual([]);
    await fill("Número de parcelas", "3");
    await userEvent.click(details);
    expect(details).toHaveTextContent(/^Mais detalhesBoleto · 3 parcelas · Mensal · com observação$/);
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(scene.sent).toHaveLength(1));
    expect(scene.sent[0].body).toMatchObject({ payment_method: "boleto", frequency: "monthly", note: "Conferido", installments: 3 });
  });

  it("says in which month an entry went when it is not the open one", async () => {
    openEntries(newEntry);
    await fillQuick();
    await press(/Mudar/);
    const field = screen.getByLabelText("Data");
    await userEvent.clear(field);
    await userEvent.type(field, "2030-01-15");
    expect(screen.getByRole("radio", { name: "Aguardando" })).toBeChecked();
    await press("Salvar");
    expect(await screen.findByText("Lançamento salvo em janeiro de 2030.")).toBeInTheDocument();
    await press("Ver");
    expect(push).toHaveBeenCalledWith("/financeiro/lancamentos?livro=empresa&ano=2030&mes=1");
  });

  it("asks before discarding what was typed", async () => {
    openEntries(newEntry);
    await type("Descrição", "Anúncio");
    await press("Cancelar");
    expect(await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" })).toBeInTheDocument();
  });
});

describe("editing", () => {
  it("sends the whole form with the version on the screen", async () => {
    scene.entries = [
      entryOf("a", { category: { id: people, name: "Pessoas" }, subcategory: { id: proLabore, name: "Pró-labore" }, note: "Nota" }),
    ];
    openEntries();
    await press("Lançamento a");
    const sheet = await screen.findByRole("dialog", { name: "Editar lançamento" });
    expect(within(sheet).getByRole("heading", { name: "Editar lançamento" })).toHaveFocus();
    await type("Descrição", "Novo nome");
    await press("Salvar");
    await waitFor(() => expect(scene.sent).toHaveLength(1));
    expect(scene.sent[0]).toMatchObject({
      method: "PUT",
      path: "books/empresa/entries/a",
      body: { version: 3, description: "Novo nome", category: people, subcategory: proLabore, note: "Nota", status: "settled" },
    });
  });

  it("asks when a commission is expected again, without the account, once it goes back to waiting", async () => {
    const account = { id: "conta", name: "Conta errada" };
    scene.entries = [entryOf("a", { origin: "commission", group: "income", category: { id: sales, name: "Vendas diretas" }, account })];
    openEntries();
    await press("Lançamento a");
    const pick = async (name: string) => userEvent.click(await screen.findByRole("radio", { name }));
    await pick("Aguardando");
    expect(screen.getByLabelText("Data")).toHaveValue("");
    expect(screen.getByLabelText("Conta ou cartão")).toHaveDisplayValue("Sem conta");
    expect(
      screen.getByText("Informe em Data quando você espera receber. Em Conta ou cartão, deixe Sem conta até o dinheiro cair. Se entrou com outro valor, volte o Valor para o que você espera receber."),
    ).toBeInTheDocument();
    await press("Salvar");
    expect(await screen.findByText("Preencha este campo.")).toBeInTheDocument();
    expect(scene.sent).toEqual([]);

    // Changing their mind gives both back.
    await pick("Efetivado");
    expect(screen.getByLabelText("Data")).toHaveValue("2026-12-10");
    expect(screen.queryByText("Preencha este campo.")).not.toBeInTheDocument();
    expect(screen.getByLabelText("Conta ou cartão")).toHaveDisplayValue("Conta errada");

    await pick("Aguardando");
    await type("Data", "2026-12-30");
    await press("Salvar");
    await waitFor(() => expect(scene.sent).toHaveLength(1));
    expect(scene.sent[0].body).toMatchObject({ status: "pending", date: "2026-12-30", account: null });
  });

  it("settles a waiting commission with the amount and the day that came, in one save", async () => {
    scene.entries = [
      entryOf("a", { origin: "commission", group: "income", category: { id: sales, name: "Vendas diretas" }, status: "pending", date: "2026-12-30" }),
    ];
    openEntries();
    await press("Lançamento a");
    await type("Valor em reais", "940,00");
    await type("Data", "2026-12-21");
    await userEvent.click(await screen.findByRole("radio", { name: "Efetivado" }));
    expect(screen.getByLabelText("Data")).toHaveValue("2026-12-21");
    await press("Salvar");
    await waitFor(() => expect(scene.sent).toHaveLength(1));
    expect(scene.sent[0]).toMatchObject({
      method: "PUT",
      path: "books/empresa/entries/a",
      body: { version: 3, amount: 94_000, date: "2026-12-21", status: "settled" },
    });
  });

  it.each([
    ["an entry that is no commission", { origin: "statement" as const }, "Aguardando"],
    ["a cancelled commission", { origin: "commission" as const }, "Cancelado"],
  ])("keeps the date and the account of %s", async (_, more, status) => {
    scene.entries = [entryOf("a", { ...more, account: { id: "conta", name: "Conta Exemplo" } })];
    openEntries();
    await press("Lançamento a");
    await userEvent.click(await screen.findByRole("radio", { name: status }));
    expect(screen.getByLabelText("Data")).toHaveValue("2026-12-10");
    expect(screen.getByLabelText("Conta ou cartão")).toHaveDisplayValue("Conta Exemplo");
  });

  it("keeps a category, a subcategory and an account that left the settings", async () => {
    scene.entries = [
      entryOf("a", {
        category: { id: "antiga", name: "Categoria antiga" },
        subcategory: { id: "sub", name: "Subcategoria antiga" },
        account: { id: "conta", name: "Conta antiga" },
      }),
    ];
    openEntries();
    await press("Lançamento a");
    expect(await screen.findByLabelText("Categoria")).toHaveDisplayValue("Categoria antiga");
    await press(/^Mais detalhes ?Subcategoria antiga · Pix$/);
    expect(screen.getByLabelText("Subcategoria (opcional)")).toHaveDisplayValue("Subcategoria antiga");
    expect(screen.getByLabelText("Conta ou cartão")).toHaveDisplayValue("Conta antiga");
  });

  it.each([
    ["an entry", "manual", /mantenha o histórico\.$/],
    ["the entry of a commission", "commission", /mantenha o histórico\. A comissão não volta para A revisar\.$/],
  ] as const)("says that removing %s cannot be undone", async (_, origin, end) => {
    scene.entries = [entryOf("a", { origin })];
    openEntries();
    await press("Lançamento a");
    await press("Excluir");
    const dialog = await screen.findByRole("alertdialog", { name: "Excluir este lançamento?" });
    expect(dialog).toHaveAccessibleDescription(/^Ele sai de todos os totais, e não dá para desfazer\./);
    expect(dialog).toHaveAccessibleDescription(end);
  });

  const toAnotherBook = "Para mudar de livro, lance de novo no outro livro e depois mude a situação deste para Cancelado.";

  it("says how to put it in another book", async () => {
    scene.entries = [entryOf("a")];
    openEntries();
    await press("Lançamento a");
    expect(await screen.findByText(toAnotherBook)).toBeInTheDocument();
  });

  it.each([
    ["there is only one book", 1, {}],
    ["it came from a commission", 2, { origin: "commission" }],
    ["it is already cancelled", 2, { status: "cancelled" }],
  ] as const)("does not when %s", async (_, books, more) => {
    scene.books = scene.books.slice(0, books);
    scene.entries = [entryOf("a", more)];
    openEntries();
    await press("Lançamento a");
    expect(await screen.findByRole("button", { name: "Excluir" })).toBeInTheDocument();
    expect(screen.queryByText(toAnotherBook)).not.toBeInTheDocument();
  });

  it("removes this installment or the next ones too", async () => {
    scene.entries = [entryOf("a", { installment: { number: 2, count: 12 } })];
    scene.removed = 4;
    openEntries();
    await press("Lançamento a");
    expect(await screen.findByText("A alteração vale só para esta parcela.")).toBeInTheDocument();
    await press("Excluir");
    const dialog = await screen.findByRole("alertdialog", { name: "Excluir este lançamento?" });
    expect(within(dialog).getByRole("radio", { name: "Só esta" })).toBeChecked();
    await userEvent.click(within(dialog).getByRole("radio", { name: /^Esta e as próximas/ }));
    await press("Excluir lançamento");
    expect(await screen.findByText("4 parcelas excluídas.")).toBeInTheDocument();
    expect(scene.sent[0]).toMatchObject({ method: "DELETE", query: "?version=3&scope=following" });
  });

  it("offers to reload when someone else changed the entry", async () => {
    scene.refusal = { status: 409, code: "conflict", message: "x" };
    openEntries();
    await press("Lançamento a");
    await type("Descrição", "Outro");
    await press("Salvar");
    expect(await screen.findByText(/Estes dados foram alterados em outro lugar/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Recarregar" })).toBeInTheDocument();
  });

  it("moves a card entry of invoice, but not over unsaved changes", async () => {
    scene.entries = [entryOf("a", { status: "pending", payment_method: "credit_card", card: { id: card, name: "Cartão Azul" } })];
    openEntries();
    await press("Lançamento a");
    const fold = await screen.findByRole("button", { name: /^Fatura de janeiro de 2027 Fecha em .* · Mover de fatura$/ });
    expect(screen.queryByRole("button", { name: /^Mover/ })).not.toBeInTheDocument();
    await userEvent.click(fold);
    expect(screen.getByRole("button", { name: "Mover para a próxima fatura" })).toBeInTheDocument();
    await type("Descrição", "Outro");
    expect(screen.queryByRole("button", { name: "Mover para a próxima fatura" })).not.toBeInTheDocument();
    await type("Descrição", "Lançamento a");
    await press("Mover para a próxima fatura");
    expect(await screen.findByText("Movido para a fatura de fevereiro de 2027.")).toBeInTheDocument();
  });
});

describe("moving an entry to another invoice", () => {
  it("opens its line again to say the refusal, when it was closed meanwhile", async () => {
    scene.entries = [entryOf("a", { status: "pending", payment_method: "credit_card", card: { id: card, name: "Cartão Azul" } })];
    openEntries();
    const { promise: held, resolve: release } = Promise.withResolvers<void>();
    server.use(
      http.put("*/api/finance/books/:book/entries/a/invoice", async () => {
        await held;
        return HttpResponse.json(
          { error: { code: "refused", field: null, message: "Este cartão foi excluído." } },
          { status: 409 },
        );
      }),
    );
    await press("Lançamento a");
    const line = await screen.findByRole("button", { name: /^Fatura de janeiro de 2027/ });
    await userEvent.click(line);
    await press("Mover para a próxima fatura");
    await userEvent.click(line);
    expect(line).toHaveAttribute("aria-expanded", "false");
    release();
    expect(await screen.findByText("Este cartão foi excluído.")).toBeVisible();
    expect(line).toHaveAttribute("aria-expanded", "true");
  });
});

describe("entries that another action controls", () => {
  const paid = { payment_method: "credit_card", card: { id: card, name: "Cartão Azul" }, is_linked: true } as const;

  it.each([
    ["pending", "confirmadas", "Se ela não estiver em Confirmadas, procure em Pendências."],
    ["cancelled", "encerradas", "Este repasse foi cancelado porque o negócio foi reaberto. Para tirar o parceiro, abra a comissão."],
  ] as const)("sends who opens the share of a partner, %s, to the commission in %s", async (status, list, text) => {
    scene.entries = [entryOf("a", { origin: "commission_share", is_linked: true, status })];
    openEntries();
    await press("Lançamento a");
    const link = await screen.findByRole("link", { name: "abra a comissão" });
    expect(new URL(link.getAttribute("href")!, "http://site").searchParams.get("ver")).toBe(list);
    expect(link.closest("p")).toHaveTextContent(text);
    expect(screen.queryByLabelText("Valor em reais")).not.toBeInTheDocument();
  });

  it("changes only category, subcategory and note, and keeps the rest as it was", async () => {
    scene.entries = [entryOf("a", { origin: "charge", is_linked: true, group: "contribution", category: { id: contributions, name: "Aportes dos sócios" } })];
    openEntries();
    await press("Lançamento a");
    expect(await screen.findByRole("link", { name: "abra a cobrança" })).toHaveAttribute(
      "href",
      "/financeiro/avisos?livro=empresa&ano=2026&mes=12",
    );
    expect(screen.queryByLabelText("Valor em reais")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Excluir" })).not.toBeInTheDocument();
    expect(within(screen.getByLabelText("Categoria")).queryByRole("option", { name: "Marketing" })).not.toBeInTheDocument();
    await type("Observação (opcional)", "Conferido");
    await press("Salvar");
    await waitFor(() => expect(scene.sent).toHaveLength(1));
    expect(scene.sent[0].body).toMatchObject({ version: 3, note: "Conferido", amount: 50_000, date: "2026-12-10", description: "Lançamento a" });
  });

  it("links a paid entry to its invoice", async () => {
    scene.entries = [entryOf("a", { ...paid, invoice_payment_id: "pago" })];
    openEntries();
    await press("Lançamento a");
    const link = await screen.findByRole("link", { name: "abra a fatura" });
    await waitFor(() =>
      expect(link).toHaveAttribute("href", `/financeiro/cartoes?livro=empresa&ano=2026&mes=12&cartao=${card}&fatura=2027-01-05`),
    );
  });

  it("does not send to the invoice of a removed card", async () => {
    scene.entries = [entryOf("a", { ...paid, card: { id: "removed", name: "Cartão Velho" }, invoice_payment_id: "pago" })];
    openEntries();
    await press("Lançamento a");
    expect(await screen.findByText(/^O cartão desta compra foi excluído e a fatura está paga/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "abra a fatura" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Salvar" })).toBeInTheDocument();
  });

  it("asks before leaving a note that was not saved", async () => {
    scene.entries = [entryOf("a", { origin: "transfer", transfer_id: "t", is_linked: true, payment_method: "transfer" })];
    openEntries();
    await press("Lançamento a");
    await type("Observação (opcional)", "Conferido");
    await press("abra a transferência");
    expect(await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" })).toBeInTheDocument();
    await press("Descartar");
    expect(await screen.findByRole("dialog", { name: "Editar transferência" })).toBeInTheDocument();
  });

  it("shows a hidden side without name, detail or change", async () => {
    scene.entries = [entryOf("a", { description: "Transferência com outro livro", origin: "transfer", has_hidden_side: true, is_linked: true })];
    openEntries();
    await press("Transferência com outro livro");
    const sheet = await screen.findByRole("dialog", { name: "Transferência com outro livro" });
    expect(await within(sheet).findByText("Só quem tem acesso aos dois livros pode alterar.")).toBeInTheDocument();
    expect(within(sheet).queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    expect(sheet).toHaveTextContent("Marketing");
  });
});

it("keeps the focus on the failure, and not on the amount, on the way back to the page", async () => {
  const { leave, comeBack } = openEntries(newEntry);
  await fillQuick();
  scene.refusal = { status: 500, code: "internal", message: "x" };
  await press("Salvar");
  await screen.findByText(saveUnconfirmed);
  leave();
  comeBack();
  const failure = (await screen.findByText(saveUnconfirmed)).closest("[data-slot=save-failure]");
  await waitFor(() => expect(failure).toHaveFocus());
});
