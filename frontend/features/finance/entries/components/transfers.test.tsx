import { QueryObserver } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { heldRequest } from "@/test/late-failure";
import type { components } from "@/lib/api/schema";
import { dropFinanceLeftBehind, readFinanceAgain } from "../../shared/api/forget-finance";
import { booksKey } from "../../shared/api/use-books";
import {
  account,
  atWidth,
  card,
  choose,
  company,
  contributions,
  entryOf,
  marketing,
  openEntries,
  otherIncome,
  partners,
  people,
  personalAccount,
  press,
  resetScene,
  scene,
  type,
} from "../test-scene";

vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro/lancamentos",
  useSearchParams: () => new URLSearchParams(),
  useRouter: () => ({ push: vi.fn() }),
}));

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  vi.restoreAllMocks();
  atWidth(false);
  resetScene();
  return () => vi.useRealTimers();
});

const today = "2026-12-22";
const openAction = async (name: string) => {
  openEntries();
  await press("Mais ações");
  await press(name);
};
const openTransfer = () => openAction("Transferência entre livros");
const goOn = async (title: string) => {
  await press("Continuar");
  await waitFor(() => expect(screen.getByRole("heading", { level: 3, name: title })).toHaveFocus());
};
const toCategories = () => goOn("Descrição e categorias");
const openPersonal = () => openAction("Gasto pago com dinheiro pessoal");

const sheetCloses = () => waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
const failure = { status: 500, code: "internal", message: "x" };
const expectSameActionId = async () => {
  scene.refusal = failure;
  await press("Salvar");
  await screen.findByText(/^Não deu para confirmar se foi salvo/);
  scene.refusal = undefined;
  await press("Salvar");
  await waitFor(() => expect(scene.sent).toHaveLength(2));
  const [first, second] = scene.sent.map(({ body }) => body?.action_id);
  expect(first).toEqual(expect.any(String));
  expect(second).toBe(first);
  await sheetCloses();
};

const side = (id: string, name: string, more: Partial<components["schemas"]["EntryDto"]>) => ({
  book: { id, name },
  entry: entryOf(`lado-${id}`, { description: "Retirada", origin: "transfer", transfer_id: "t", is_linked: true, payment_method: "transfer", ...more }),
});
const sender = (more = {}) =>
  side("empresa", "Imobiliária Exemplo", { group: "withdrawal", category: { id: partners, name: "Retiradas dos sócios" }, note: "Nota de saída", ...more });
const receiver = (more = {}) =>
  side("pessoal", "Pessoal Exemplo", { group: "income", category: { id: otherIncome, name: "Outras receitas" }, ...more });

const openSaved = async (transfer: NonNullable<typeof scene.transfer>, link = "abra a transferência") => {
  scene.transfer = transfer;
  scene.entries = [transfer.expense?.entry ?? transfer.receiver.entry];
  const page = openEntries();
  await press(scene.entries[0].description);
  await press(link);
  return page;
};

describe("new transfer", () => {
  it("suggests categories and description, sums it up and sends both sides", async () => {
    await openTransfer();
    expect(await screen.findByLabelText("Categoria em Imobiliária Exemplo")).toHaveValue(partners);
    expect(await screen.findByLabelText("Categoria em Pessoal Exemplo")).toHaveValue(otherIncome);
    expect(screen.getByText("É pró-labore? Escolha Pessoas aqui e Trabalho no livro pessoal.")).toBeInTheDocument();
    expect(screen.getByLabelText("Descrição")).toHaveValue("Retirada para Pessoal Exemplo");
    await type("Valor em reais", "5000");
    expect(screen.getByRole("radio", { name: "Efetivado" })).toBeVisible();
    expect(screen.getByLabelText("Categoria em Pessoal Exemplo")).not.toBeVisible();
    await toCategories();
    await choose("Conta bancária em Pessoal Exemplo (opcional)", "Banco Pessoal");
    expect(
      screen.getByText("Sai R$ 5.000,00 de Imobiliária Exemplo (Retirada) e entra em Pessoal Exemplo (Receita)."),
    ).toBeVisible();
    await press("Salvar");
    expect(await screen.findByText("Transferência registrada.")).toBeInTheDocument();
    expect(scene.sent).toEqual([
      {
        method: "POST",
        path: "transfers",
        query: "",
        body: {
          action_id: expect.any(String),
          amount: 500_000,
          date: today,
          description: "Retirada para Pessoal Exemplo",
          status: "settled",
          sender: { book: "empresa", category: partners, subcategory: null, account: null },
          receiver: { book: "pessoal", category: otherIncome, subcategory: null, account: personalAccount },
        },
      },
    ]);
  });

  it("inverts the books with new suggestions, keeping each account and a description of the person", async () => {
    await openTransfer();
    await screen.findByLabelText("Categoria em Imobiliária Exemplo");
    await choose("Conta bancária em Imobiliária Exemplo (opcional)", "Banco Exemplo");
    await press("Inverter");
    expect(screen.getByLabelText("De")).toHaveValue("pessoal");
    expect(await screen.findByLabelText("Categoria em Pessoal Exemplo")).toHaveValue(company);
    expect(screen.getByLabelText("Categoria em Imobiliária Exemplo")).toHaveValue(contributions);
    expect(screen.getByLabelText("Conta bancária em Imobiliária Exemplo (opcional)")).toHaveValue(account);
    expect(screen.getByLabelText("Descrição")).toHaveValue("Aporte de Pessoal Exemplo");
    await type("Valor em reais", "1");
    await toCategories();
    await type("Descrição", "Reforço");
    await press("Voltar");
    expect(screen.getByLabelText("Valor em reais")).toHaveValue("1,00");
    await press("Inverter");
    expect(screen.getByLabelText("Descrição")).toHaveValue("Reforço");
  });

  it("repeats the action id when the person tries again", async () => {
    await openTransfer();
    await screen.findByLabelText("Categoria em Pessoal Exemplo");
    await type("Valor em reais", "1");
    await toCategories();
    await expectSameActionId();
  });

  it("refuses the same book twice, saying why", async () => {
    await openTransfer();
    await choose("Para", "Imobiliária Exemplo · Empresa (PJ)");
    await press("Continuar");
    expect(await screen.findByText(/^Escolha dois livros diferentes\. Mover dinheiro entre contas/)).toBeVisible();
    expect(scene.sent).toEqual([]);
  });

  it("leaves the category empty when the suggested one is gone", async () => {
    scene.catalogs.pessoal.categories = scene.catalogs.pessoal.categories.filter(({ id }) => id !== otherIncome);
    await openTransfer();
    expect(await screen.findByLabelText("Categoria em Pessoal Exemplo")).toHaveValue("");
    await type("Valor em reais", "1");
    await toCategories();
    await press("Salvar");
    expect(await screen.findByText("Escolha uma categoria.")).toBeInTheDocument();
  });

  it("puts a refusal of one side in the field of that side", async () => {
    scene.refusal = { status: 422, code: "validation", message: "Escolha uma opção deste livro.", field: "receiver.account" };
    await openTransfer();
    await screen.findByLabelText("Categoria em Pessoal Exemplo");
    await type("Valor em reais", "1");
    await toCategories();
    await press("Salvar");
    await screen.findByText("Escolha uma opção deste livro.");
    expect(screen.getByLabelText("Conta bancária em Pessoal Exemplo (opcional)")).toBeInvalid();
  });

  it("goes back to the step of a refused amount, with the focus on it", async () => {
    scene.refusal = { status: 422, code: "validation", message: "Valor recusado.", field: "amount" };
    await openTransfer();
    await screen.findByLabelText("Categoria em Pessoal Exemplo");
    await type("Valor em reais", "1");
    await toCategories();
    await press("Salvar");
    expect(await screen.findByText("Valor recusado.")).toBeVisible();
    await waitFor(() => expect(screen.getByLabelText("Valor em reais")).toHaveFocus());
  });

  it("explains what is needed to whoever has one book", async () => {
    scene.books = scene.books.slice(0, 1);
    await openTransfer();
    expect(await screen.findByText("Para transferir, você precisa ter acesso a dois livros.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Criar livro" })).toHaveAttribute(
      "href",
      "/financeiro/ajustes?secao=livros&novo=1",
    );
  });

  it("keeps what was typed in a new entry", async () => {
    openEntries("?livro=empresa&ano=2026&mes=12&novo=1");
    await type("Valor em reais", "300");
    await type("Descrição", "Reforço");
    await userEvent.click(screen.getByRole("radio", { name: "Aporte" }));
    await press("Registre como transferência");
    const sheet = await screen.findByRole("dialog", { name: "Transferência entre livros" });
    expect(within(sheet).getByLabelText("De")).toHaveValue("pessoal");
    expect(within(sheet).getByLabelText("Para")).toHaveValue("empresa");
    expect(within(sheet).getByLabelText("Valor em reais")).toHaveValue("300,00");
    expect(within(sheet).getByLabelText("Descrição")).toHaveValue("Reforço");
    await userEvent.keyboard("{Escape}");
    expect(await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" })).toBeInTheDocument();
  });
});

describe("saved transfer", () => {
  it("sends the version that is on the screen, even after a reload with the sheet open", async () => {
    await openSaved({ id: "t", version: "v1", sender: sender(), receiver: receiver() });
    await type("Valor em reais", "700");
    scene.transfer = { id: "t", version: "v2", sender: sender(), receiver: receiver() };
    scene.refusal = failure;
    await press("Salvar");
    await waitFor(() => expect(scene.transferReads).toBe(2));
    scene.refusal = undefined;
    await press("Salvar");
    await waitFor(() => expect(scene.sent.map(({ body }) => body?.version)).toEqual(["v1", "v1"]));
    await sheetCloses();
  });

  it("opens again with the version of now", async () => {
    await openSaved({ id: "t", version: "v1", sender: sender(), receiver: receiver() });
    await screen.findByLabelText("Valor em reais");
    await press("Cancelar");
    await sheetCloses();
    scene.transfer = { id: "t", version: "v2", sender: sender({ amount: 90_000 }), receiver: receiver({ amount: 90_000 }) };
    await press(scene.entries[0].description);
    await press("abra a transferência");
    expect(await screen.findByLabelText("Valor em reais")).toHaveValue("900,00");
    await press("Salvar");
    await waitFor(() => expect(scene.sent[0]?.body).toMatchObject({ version: "v2", amount: 90_000 }));
    await sheetCloses();
  });

  it("comes back from another page with what was typed, and with the version that it was typed over", async () => {
    const { leave, comeBack } = await openSaved({ id: "t", version: "v1", sender: sender(), receiver: receiver() });
    await type("Valor em reais", "700");
    // The app keeps the blur of a page that was hidden away from the form (useQuietHiddenFields). This scene does not.
    await userEvent.tab();
    leave();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    scene.transfer = { id: "t", version: "v2", sender: sender(), receiver: receiver() };
    comeBack();
    await waitFor(() => expect(scene.transferReads).toBe(2));
    await act(() => new Promise((resolve) => setTimeout(resolve, 200)));
    expect(within(await screen.findByRole("dialog", { name: "Editar transferência" })).getByLabelText("Valor em reais")).toHaveValue("700,00");
    expect(screen.queryByText("O que você digitou não foi salvo.")).not.toBeInTheDocument();
    await press("Salvar");
    await waitFor(() => expect(scene.sent[0]?.body).toMatchObject({ version: "v1", amount: 70_000 }));
    await sheetCloses();
  });

  it("changes both sides, keeping the note of each one", async () => {
    await openSaved({ id: "t", version: "v1", sender: sender(), receiver: receiver() });
    await type("Valor em reais", "700");
    await type("Descrição", "Retirada de dezembro");
    await press("Salvar");
    expect(await screen.findByText("Transferência salva.")).toBeInTheDocument();
    const shared = { description: "Retirada de dezembro", subcategory: null, account: null };
    expect(scene.sent[0]).toMatchObject({
      method: "PUT",
      path: "transfers/t",
      body: {
        version: "v1",
        amount: 70_000,
        date: "2026-12-10",
        status: "settled",
        sender: { ...shared, category: partners, note: "Nota de saída" },
        receiver: { ...shared, category: otherIncome, note: null },
        expense: null,
      },
    });
  });

  it("with one description, shows its refusal in the field", async () => {
    await openSaved({ id: "t", version: "v1", sender: sender(), receiver: receiver() });
    scene.refusal = { status: 422, code: "validation", message: "Este texto trouxe um caractere invisível, comum ao copiar e colar. Apague e digite de novo.", field: "description" };
    await type("Descrição", "Outra");
    await press("Salvar");
    await screen.findByText("Este texto trouxe um caractere invisível, comum ao copiar e colar. Apague e digite de novo.");
    expect(screen.getByLabelText("Descrição")).toBeInvalid();
  });

  it("with two descriptions, says in which books the refused one may be", async () => {
    await openSaved({ id: "t", version: "v1", sender: sender({ description: "Saída" }), receiver: receiver({ description: "Entrada", date: "2026-12-12" }) });
    expect(await screen.findByLabelText("Descrição em Imobiliária Exemplo")).toHaveValue("Saída");
    expect(screen.getByLabelText("Descrição em Pessoal Exemplo")).toHaveValue("Entrada");
    expect(screen.getByLabelText("Data")).toHaveValue("2026-12-12");
    expect(screen.getByText(/Ao salvar, todos ficam com a data e a situação daqui/)).toBeInTheDocument();
    scene.refusal = { status: 422, code: "validation", message: "Este texto trouxe um caractere invisível, comum ao copiar e colar. Apague e digite de novo.", field: "description" };
    await press("Salvar");
    expect(
      await screen.findByText(
        "Confira a descrição em Imobiliária Exemplo e em Pessoal Exemplo: Este texto trouxe um caractere invisível, comum ao copiar e colar. Apague e digite de novo.",
      ),
    ).toBeInTheDocument();
  });

  it("says where to correct a refused note, which is not in this form", async () => {
    await openSaved({ id: "t", version: "v1", sender: sender(), receiver: receiver() });
    scene.refusal = { status: 422, code: "validation", message: "Use até 2000 caracteres.", field: "note" };
    await press("Salvar");
    expect(await screen.findByText(/^Confira a observação em Imobiliária Exemplo e em Pessoal Exemplo/)).toBeInTheDocument();
  });

  it("does not offer an account to a side paid with a card", async () => {
    const onCard = { card: { id: card, name: "Cartão Azul" }, payment_method: "credit_card", origin: "manual", status: "pending", group: "expense", category: { id: marketing, name: "Marketing" } };
    await openSaved({ id: "t", version: "v1", sender: sender(onCard), receiver: receiver() });
    expect(await screen.findByText(/^Pago com o cartão Cartão Azul/)).toBeInTheDocument();
    expect(screen.queryByLabelText("Conta bancária em Imobiliária Exemplo (opcional)")).not.toBeInTheDocument();
    expect(screen.queryByText(/data ou situação diferentes/)).not.toBeInTheDocument();
  });

  it("keeps each side in a closed row that says what is in it", async () => {
    await openSaved({ id: "t", version: "v1", sender: sender(), receiver: receiver() });
    const row = await screen.findByRole("button", { name: "Em Pessoal Exemplo Outras receitas · Sem conta" });
    expect(row).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByRole("button", { name: "Em Imobiliária Exemplo Retiradas dos sócios · Sem conta" })).toBeVisible();
    expect(screen.getByLabelText("Valor em reais")).toBeVisible();
    expect(await screen.findByLabelText("Categoria em Pessoal Exemplo")).not.toBeVisible();
    await userEvent.click(row);
    expect(screen.getByLabelText("Categoria em Pessoal Exemplo")).toBeVisible();
    await choose("Conta bancária em Pessoal Exemplo (opcional)", "Banco Pessoal");
    await userEvent.click(row);
    expect(row).toHaveAccessibleName("Em Pessoal Exemplo Outras receitas · Banco Pessoal");
    expect(screen.getByLabelText("Conta bancária em Pessoal Exemplo (opcional)")).not.toBeVisible();
  });

  it("opens the row of the side with an error, with the focus on the field", async () => {
    await openSaved({ id: "t", version: "v1", sender: sender(), receiver: receiver() });
    await choose("Categoria em Pessoal Exemplo", "Escolha uma categoria");
    await press("Salvar");
    expect(await screen.findByText("Escolha uma categoria.")).toBeVisible();
    await waitFor(() => expect(screen.getByLabelText("Categoria em Pessoal Exemplo")).toHaveFocus());
    expect(screen.getByLabelText("Categoria em Imobiliária Exemplo")).not.toBeVisible();
    expect(scene.sent).toEqual([]);
  });

  it("removes both sides after confirming", async () => {
    await openSaved({ id: "t", version: "v1", sender: sender(), receiver: receiver() });
    await press("Excluir transferência");
    const dialog = await screen.findByRole("alertdialog", { name: "Excluir a transferência?" });
    expect(dialog).toHaveTextContent("Os dois lados serão excluídos.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Excluir transferência" }));
    expect(await screen.findByText("Transferência excluída.")).toBeInTheDocument();
    expect(scene.sent[0]).toMatchObject({ method: "DELETE", path: "transfers/t", query: "?version=v1" });
    await sheetCloses();
  });
});

describe("saved before the categories of the other book arrive", () => {
  const fill = async () => {
    const { held, release } = heldRequest();
    scene.heldCatalog = held;
    await openTransfer();
    await type("Valor em reais", "5000");
    await toCategories();
    return release;
  };

  it("waits for the suggestion and saves in one click", async () => {
    const release = await fill();
    await press("Salvar");
    expect(await screen.findByRole("button", { name: "Salvando…" })).toBeInTheDocument();
    expect(scene.sent).toEqual([]);
    release();
    expect(await screen.findByText("Transferência registrada.")).toBeInTheDocument();
    expect(scene.sent).toHaveLength(1);
    expect(scene.sent[0].body).toMatchObject({ amount: 500_000, receiver: { book: "pessoal", category: otherIncome } });
  });

  it("asks for the category when none is suggested", async () => {
    scene.catalogs.pessoal.categories = scene.catalogs.pessoal.categories.filter(({ id }) => id !== otherIncome);
    const release = await fill();
    await press("Salvar");
    release();
    expect(await screen.findByText("Escolha uma categoria.")).toBeInTheDocument();
    expect(screen.getByLabelText("Categoria em Pessoal Exemplo")).toHaveFocus();
    expect(scene.sent).toEqual([]);
  });

  it("does not send a description that is still being typed", async () => {
    const release = await fill();
    await press("Salvar");
    await userEvent.type(screen.getByLabelText("Descrição"), "0");
    release();
    expect(await screen.findByLabelText("Categoria em Pessoal Exemplo")).toHaveValue(otherIncome);
    expect(await screen.findByRole("button", { name: "Salvar" })).toBeInTheDocument();
    expect(scene.sent).toEqual([]);
  });

  it("does not send when the books are inverted while waiting", async () => {
    const release = await fill();
    await press("Salvar");
    await screen.findByRole("button", { name: "Salvando…" });
    await press("Voltar");
    await press("Inverter");
    expect(screen.getByRole("button", { name: "Continuar" })).toBeInTheDocument();
    release();
    expect(await screen.findByLabelText("Categoria em Pessoal Exemplo")).toHaveValue(company);
    expect(scene.sent).toEqual([]);
  });

  it("sends nothing while it asks whether to discard", async () => {
    const release = await fill();
    await press("Salvar");
    await userEvent.keyboard("{Escape}");
    await screen.findByRole("alertdialog");
    release();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    await press("Continuar editando");
    expect(await screen.findByLabelText("Categoria em Pessoal Exemplo")).toHaveValue(otherIncome);
    expect(scene.sent).toEqual([]);
  });

  it("sends nothing when it was discarded while waiting", async () => {
    const release = await fill();
    await press("Salvar");
    await userEvent.keyboard("{Escape}");
    await press("Descartar");
    release();
    await sheetCloses();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(scene.sent).toEqual([]);
  });

  it("takes the person to the categories that could not be read", async () => {
    delete scene.catalogs.pessoal;
    const release = await fill();
    await press("Salvar");
    release();
    const problem = "Não foi possível carregar as categorias deste livro.";
    await screen.findByText(problem, {}, { timeout: 15_000 });
    await waitFor(() => expect(document.activeElement).toContainElement(screen.getByText(problem)));
    expect(document.activeElement).toHaveAttribute("role", "alert");
    expect(scene.sent).toEqual([]);
  });
});

describe("expense paid with personal money", () => {
  const fill = async () => {
    await type("Valor em reais", "187,45");
    await type("Descrição", "Placa");
    await choose("Categoria do gasto", "Marketing");
    await goOn("Livro pessoal e situação");
  };

  it("asks for the expense first, and keeps it on the way back", async () => {
    await openPersonal();
    await press("Continuar");
    expect(await screen.findByText("Escolha uma categoria.")).toBeVisible();
    await fill();
    expect(screen.getByLabelText("Descrição")).not.toBeVisible();
    await press("Voltar");
    expect(screen.getByLabelText("Descrição")).toBeVisible();
    expect(screen.getByLabelText("Descrição")).toHaveValue("Placa");
    expect(scene.sent).toEqual([]);
  });

  it("creates expense and contribution, without a personal book", async () => {
    await openPersonal();
    await fill();
    expect(screen.queryByLabelText("Categoria do aporte")).not.toBeInTheDocument();
    expect(screen.getByText(/O aporte aparece em Conciliação/)).toBeInTheDocument();
    await type("Observação (opcional)", "Nota 12");
    await press("Salvar");
    expect(await screen.findByText("Gasto e aporte registrados.")).toBeInTheDocument();
    expect(scene.sent[0]).toMatchObject({
      path: "personal-money-expenses",
      body: {
        book: "empresa",
        amount: 18_745,
        date: today,
        description: "Placa",
        status: "settled",
        note: "Nota 12",
        expense: { category: marketing, subcategory: null },
        receiver: { category: contributions, subcategory: null },
        sender: null,
      },
    });
  });

  it("repeats the action id when the person tries again", async () => {
    await openPersonal();
    await fill();
    await expectSameActionId();
  });

  it("says where it also appears when the personal book is chosen", async () => {
    await openPersonal();
    await fill();
    await choose("Livro pessoal de onde saiu (opcional)", "Pessoal Exemplo");
    expect(await screen.findByText("O gasto também aparece em Pessoal Exemplo, na categoria Empresa.")).toBeInTheDocument();
    await press("Salvar");
    await waitFor(() =>
      expect(scene.sent[0]?.body).toMatchObject({
        sender: { book: "pessoal", category: company, subcategory: null, account: null },
      }),
    );
  });

  it("waits for the categories of the personal book", async () => {
    const { held, release } = heldRequest();
    scene.heldCatalog = held;
    await openPersonal();
    await fill();
    await choose("Livro pessoal de onde saiu (opcional)", "Pessoal Exemplo");
    await press("Salvar");
    expect(await screen.findByRole("button", { name: "Salvando…" })).toBeInTheDocument();
    release();
    await waitFor(() => expect(scene.sent[0]?.body).toMatchObject({ sender: { book: "pessoal", category: company } }));
    expect(scene.sent).toHaveLength(1);
  });

  it("asks for the contribution category when the suggested one is gone", async () => {
    scene.catalogs.empresa.categories = scene.catalogs.empresa.categories.map((category) =>
      category.id === contributions ? { ...category, name: "Aportes" } : category,
    );
    await openPersonal();
    await fill();
    await press("Salvar");
    expect(await screen.findByText("Escolha uma categoria.")).toBeInTheDocument();
    await choose("Categoria do aporte", "Aportes");
    await press("Salvar");
    await waitFor(() => expect(scene.sent).toHaveLength(1));
  });

  it("is not offered in a personal book", async () => {
    openEntries("?livro=pessoal&ano=2026&mes=12");
    await press("Mais ações");
    expect(await screen.findByRole("button", { name: "Transferência entre livros" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Gasto pago com dinheiro pessoal" })).not.toBeInTheDocument();
  });

  it("changes and removes everything created together", async () => {
    const personal = { payment_method: "other", description: "Placa" } as const;
    await openSaved(
      {
        id: "t",
        version: "v1",
        sender: side("pessoal", "Pessoal Exemplo", { ...personal, category: { id: company, name: "Empresa" } }),
        receiver: side("empresa", "Imobiliária Exemplo", { ...personal, group: "contribution", category: { id: contributions, name: "Aportes dos sócios" } }),
        expense: side("empresa", "Imobiliária Exemplo", { ...personal, note: "Nota 12" }),
      },
      "abra o gasto",
    );
    await choose("Categoria em Imobiliária Exemplo (gasto)", "Pessoas");
    await press("Excluir gasto e aporte");
    expect(await screen.findByRole("alertdialog")).toHaveTextContent(
      "O gasto, o aporte e o lançamento em Pessoal Exemplo serão excluídos.",
    );
    await press("Cancelar");
    await press("Salvar");
    await waitFor(() => expect(scene.sent).toHaveLength(1));
    expect(scene.sent[0].body).toMatchObject({
      sender: { category: company },
      receiver: { category: contributions, note: null },
      expense: { category: people, note: "Nota 12" },
    });
  });
});

describe.each([
  ["Editar transferência", () => openSaved({ id: "t", version: "v1", sender: sender(), receiver: receiver() })],
  [
    "Novo lançamento",
    async () => {
      const page = openEntries();
      await press("Novo lançamento");
      return page;
    },
  ],
])("a change of role with text in %s", (name, open) => {
  // What FinanceWatch does.
  const changeRole = (client: Awaited<ReturnType<typeof open>>["client"]) =>
    act(() => {
      dropFinanceLeftBehind(client);
      readFinanceAgain(client);
    });
  const lost = "O que você digitou não foi salvo.";
  const wait = (time: number) => act(() => new Promise((resolve) => setTimeout(resolve, time)));
  const amount = () => screen.findByLabelText("Valor em reais");
  const typeAmount = async () => {
    await amount();
    await type("Valor em reais", "700");
    await userEvent.tab();
  };

  it("closes the sheet and says that the text is gone, once, on the way back from another page of Financeiro", async () => {
    const { client, leave, comeBack } = await open();
    await typeAmount();
    leave();
    // The other page shows the books, which stay.
    const books = new QueryObserver(client, { queryKey: booksKey, queryFn: () => Promise.resolve(scene.books) });
    onTestFinished(books.subscribe(() => {}));
    await wait(50);
    changeRole(client);
    await wait(50);
    comeBack();
    expect(await screen.findByText(lost)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await wait(300);
    expect(screen.getAllByText(lost)).toHaveLength(1);
    expect(screen.queryByText(/700/)).not.toBeInTheDocument();
  });

  it("keeps the sheet that is on the screen, with what was typed", async () => {
    const { client } = await open();
    await typeAmount();
    changeRole(client);
    await wait(400);
    expect(screen.getByRole("dialog", { name })).toBeInTheDocument();
    expect(await amount()).toHaveValue("700,00");
    expect(screen.queryByText(lost)).not.toBeInTheDocument();
  });
});
