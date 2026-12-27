import { describe, expect, test } from "vitest";
import type { StatementColumns, StatementLine } from "./api/imports";
import { changedNumbers, detailOf, nameOf, noChoices, rowsOf, summaryOf, withCategory, withTicks } from "./lines";
import { columnsSchema, exampleOf, fileSchema, suggestedColumns, type ColumnValues } from "./schemas/import";

const line = (number: number, more: Partial<StatementLine> = {}): StatementLine => ({
  number,
  date: "2026-12-10",
  description: `Linha ${number}`,
  amount: 1_000,
  direction: "in",
  situation: "new",
  ...more,
});
const category = (id: string, group: "income" | "expense") => ({ id, name: id, group, version: 1 });
const catalog = [category("venda", "income"), category("mercado", "expense")];

describe("lines", () => {
  test("only a new line starts ticked, and a repeated or unreadable one cannot be", () => {
    const lines = [
      line(1),
      line(2, { situation: "similar" }),
      line(3, { situation: "already_imported", date: "2026-12-01" }),
      line(4, { situation: "error", amount: null, direction: null }),
    ];
    expect(rowsOf(lines, noChoices, catalog).map(({ ticked }) => ticked)).toEqual([true, false, false, false]);
    const all = withTicks(noChoices, rowsOf(lines, noChoices, catalog), true);
    expect(rowsOf(lines, all, catalog).map(({ ticked }) => ticked)).toEqual([true, true, false, false]);
  });

  test("among the days that went in before, both included, a new line starts out", () => {
    const before = (number: number, date: string) => line(number, { situation: "already_imported", date });
    const days = ["2026-12-04", "2026-12-05", "2026-12-10", "2026-12-15", "2026-12-16"];
    // Not in the order of the days: a bank may put the newest first.
    const lines = [before(11, "2026-12-15"), ...days.map((date, index) => line(index + 1, { date })), before(12, "2026-12-05")];
    const news = rowsOf(lines, noChoices, catalog).filter(({ selectable }) => selectable);
    expect(news.map(({ held }) => held)).toEqual([false, true, true, true, false]);
    expect(news.map(({ ticked }) => ticked)).toEqual([true, false, false, false, true]);
  });

  test("a tick is forgotten when the situation of its line changes", () => {
    const chosen = withTicks(noChoices, rowsOf([line(1)], noChoices, catalog), true);
    expect(rowsOf([line(1, { situation: "similar" })], chosen, catalog)[0].ticked).toBe(false);
  });

  test("the answer that settles is forgotten when the entry was settled meanwhile, and never becomes new money", () => {
    const waits = { id: "e", date: "2026-12-09", description: "Aluguel", amount: 1_000, kind: "other" as const, status: "pending" as const, can_settle: true };
    const before = line(1, { situation: "similar", similar: waits });
    const chosen = withCategory(withTicks(noChoices, rowsOf([before], noChoices, catalog), true, true), rowsOf([before], noChoices, catalog), "venda");
    expect(rowsOf([before], chosen, catalog)[0]).toMatchObject({ ticked: true, settles: true, category: "" });
    const after = line(1, { situation: "similar", similar: { ...waits, status: "settled", can_settle: false } });
    expect(rowsOf([after], chosen, catalog)[0]).toMatchObject({ ticked: false, settles: false, asks: false });
  });

  test("a category that left the book or is of the other direction does not count", () => {
    const rows = rowsOf([line(1), line(2, { direction: "out" })], noChoices, catalog);
    const chosen = withCategory(noChoices, rows, "venda");
    expect(rowsOf([line(1), line(2, { direction: "out" })], chosen, catalog).map((row) => row.category)).toEqual(["venda", ""]);
    expect(rowsOf([line(1)], chosen, [])[0].category).toBe("");
  });

  test("the summary adds only the ticked lines", () => {
    const lines = [line(1), line(2, { direction: "out", amount: 300 }), line(3, { situation: "similar" })];
    const { ticked, missing, similar, incoming, outgoing } = summaryOf(rowsOf(lines, noChoices, catalog));
    expect([ticked.length, missing.length, similar, incoming, outgoing]).toEqual([2, 2, 0, 1_000, 300]);
  });

  test("names, reasons and changes", () => {
    const similar = { id: "e", date: "2026-12-09", description: "Aluguel", amount: 1_000, kind: "other" as const, status: "settled" as const, can_settle: false };
    expect(nameOf(line(1, { direction: "out" }))).toBe("Linha 1, 10/12/2026, menos R$ 10,00, Nova");
    expect(nameOf(line(1, { date: null, amount: null, situation: "error" }))).toBe("Linha 1, Data não lida, Valor não lido, Com erro");
    expect(detailOf(line(1, { situation: "similar", similar }))).toBe("Parecida com Aluguel, 09/12/2026, R$\u00a010,00.");
    expect(detailOf(line(1, { situation: "similar", similar: { ...similar, kind: "invoice", description: "Cartão Azul" } }))).toBe(
      "Parece o pagamento da fatura de Cartão Azul, já registrado em 09/12/2026. Se for, não importe esta linha.",
    );
    const moved = line(1, { situation: "similar", similar: { ...similar, kind: "account_move", description: "Poupança" } });
    expect(detailOf(moved)).toBe(
      "Parece a movimentação com a conta Poupança, já registrada em 09/12/2026. Se for, não importe esta linha.",
    );
    expect(rowsOf([moved], noChoices, catalog)[0]).toMatchObject({ selectable: true, asks: false, ticked: false });
    for (const kind of ["charge", "loan"] as const) {
      expect(detailOf(line(1, { situation: "similar", similar: { ...similar, kind } }))).toBe(
        "Parece Aluguel, já registrada em 09/12/2026. Se for, não importe esta linha.",
      );
    }
    const waits = { ...similar, status: "pending" as const };
    expect(detailOf(line(1, { situation: "similar", similar: waits }))).toBe(
      "Parecida com Aluguel, 09/12/2026, R$\u00a010,00, que ainda está em Aguardando. Se for o mesmo dinheiro, não importe esta linha: em Lançamentos, toque em Marcar como efetivado. Em transferência, abra o lançamento e mude a situação por lá.",
    );
    expect(detailOf(line(1, { situation: "similar", similar: { ...waits, kind: "awaited_commission", can_settle: true } }))).toBe(
      "Pode ser a comissão que você espera: Aluguel, prevista para 09/12/2026.",
    );
    expect(detailOf(line(1, { situation: "similar", similar: { ...waits, kind: "awaited_share", description: "Repasse" } }))).toBe(
      "Parece o que falta repassar ao parceiro: Repasse, previsto para 09/12/2026. Se for, não importe esta linha: em Comissões, toque em Marcar como repassado.",
    );
    expect(detailOf(line(1, { situation: "similar", similar: { ...waits, kind: "charge" } }))).toBe(
      "Parece a cobrança Aluguel, de 09/12/2026, que ainda está em Aguardando. Se for, não importe esta linha: em Cobranças, toque em Registrar pagamento.",
    );
    const mayBe = line(1, { situation: "similar", similar: { ...waits, can_settle: true } });
    expect(detailOf(mayBe)).toBe("Pode ser um lançamento que ainda está em Aguardando: Aluguel, previsto para 09/12/2026.");
    expect(nameOf(mayBe)).toMatch(/, Confira$/);
    expect(changedNumbers([line(1), line(2)], [line(1), line(2, { situation: "similar" })])).toEqual([2]);
    // Settled in another tab: the same entry, and no longer to settle here.
    expect(changedNumbers([mayBe], [line(1, { situation: "similar", similar })])).toEqual([1]);
  });
});

const cell = (text: string, more = {}) => ({ text, ...more });
const table: StatementColumns = {
  rows: [
    [cell("Data"), cell("Histórico"), cell("Crédito"), cell("Débito")],
    [cell("Saldo anterior"), cell(""), cell(""), cell("")],
    [cell("22/12/2026", { date: "2026-12-22" }), cell("Pix"), cell(""), cell("50,00", { amount: 5_000 })],
  ],
  suggestion: { has_header: true, date_column: 0, description_column: 1, credit_column: 2, debit_column: 3 },
};
const values = suggestedColumns(table);
const problems = (more: Partial<ColumnValues>) =>
  columnsSchema.safeParse({ ...values, ...more }).error?.issues.map(({ path, message }) => [path[0], message]);

describe("columns", () => {
  test("the suggestion fills the form, column 0 included", () => {
    expect(values).toEqual({ date: "0", description: "1", kind: "two", amount: "", credit: "2", debit: "3", has_header: true });
    expect(columnsSchema.parse(values)).toEqual({
      date_column: 0,
      description_column: 1,
      credit_column: 2,
      debit_column: 3,
      has_header: true,
    });
  });

  test("a column is needed and used once", () => {
    expect(problems({ date: "" })).toEqual([["date", "Preencha este campo."]]);
    expect(problems({ debit: "0" })).toEqual([["debit", "Esta coluna já foi usada em Data."]]);
    expect(problems({ kind: "one", amount: "2", credit: "0", debit: "0" })).toBeUndefined();
  });

  test("the example is the first line that can be read", () => {
    expect(exampleOf(table, values)).toEqual({ date: "2026-12-22", description: "Pix", amount: -5_000 });
    expect(exampleOf(table, { ...values, date: "1" })?.date).toBeUndefined();
    expect(exampleOf(table, { ...values, kind: "one", amount: "1" })?.amount).toBeUndefined();
    const both = [cell("x", { date: "2026-12-22" }), cell("Pix"), cell("1", { amount: 100 }), cell("2", { amount: 200 })];
    expect(exampleOf({ ...table, rows: [both] }, { ...values, has_header: false })?.amount).toBeUndefined();
    expect(exampleOf({ ...table, rows: table.rows.slice(0, 1) }, values)).toBeUndefined();
  });
});

test("an empty or large file is refused before it is sent", () => {
  const sized = (size: number) => Object.defineProperty(new File([], "extrato.ofx"), "size", { value: size });
  const message = (file: File | null) => fileSchema.safeParse({ account: "a", file }).error?.issues[0].message;
  expect(message(null)).toBe("Escolha um arquivo.");
  expect(message(sized(0))).toBe("Este arquivo não tem lançamentos. Baixe o extrato de novo, com um período em que houve movimento.");
  expect(message(sized(5 * 1024 * 1024 + 1))).toBe("O arquivo passa de 5 MB. Baixe um período menor.");
  expect(message(sized(5 * 1024 * 1024))).toBeUndefined();
});
