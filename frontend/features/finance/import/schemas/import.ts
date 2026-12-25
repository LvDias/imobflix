import { z } from "zod";
import { requiredField } from "@/components/shared/messages";
import { choiceSchema } from "../../shared/schemas/fields";
import type { ColumnsQuery, StatementColumns } from "../api/imports";

const maxBytes = 5 * 1024 * 1024;

function fileProblem(file: File | null) {
  if (!file) return "Escolha um arquivo.";
  if (file.size === 0) return "Este arquivo não tem lançamentos. Baixe o extrato de novo, com um período em que houve movimento.";
  if (file.size > maxBytes) return "O arquivo passa de 5 MB. Baixe um período menor.";
}

export const fileSchema = z.object({
  account: choiceSchema(),
  file: z.custom<File | null>().transform((file, context) => {
    const message = fileProblem(file);
    if (file && !message) return file;
    context.addIssue({ code: "custom", message });
    return z.NEVER;
  }),
});

export const columnLabels = {
  date: "Data",
  description: "Descrição",
  amount: "Valor",
  credit: "Entradas",
  debit: "Saídas",
};
type ColumnName = keyof typeof columnLabels;

export const columnFields: Record<string, ColumnName> = {
  date_column: "date",
  description_column: "description",
  amount_column: "amount",
  credit_column: "credit",
  debit_column: "debit",
};

const column = z.string();

export const columnsSchema = z
  .object({
    date: column,
    description: column,
    kind: z.enum(["one", "two"]),
    amount: column,
    credit: column,
    debit: column,
    has_header: z.boolean(),
  })
  .transform((values, context): ColumnsQuery => {
    const used: ColumnName[] = ["date", "description", ...(values.kind === "one" ? (["amount"] as const) : (["credit", "debit"] as const))];
    used.forEach((name, index) => {
      const twin = used.slice(0, index).find((other) => values[other] === values[name]);
      if (!values[name]) context.addIssue({ code: "custom", path: [name], message: requiredField });
      else if (twin) {
        context.addIssue({ code: "custom", path: [name], message: `Esta coluna já foi usada em ${columnLabels[twin]}.` });
      }
    });
    return {
      date_column: Number(values.date),
      description_column: Number(values.description),
      ...(values.kind === "one"
        ? { amount_column: Number(values.amount) }
        : { credit_column: Number(values.credit), debit_column: Number(values.debit) }),
      has_header: values.has_header,
    };
  });

export type ColumnValues = z.input<typeof columnsSchema>;

export function suggestedColumns({ suggestion }: StatementColumns): ColumnValues {
  const text = (index?: number | null) => (index === undefined || index === null ? "" : String(index));
  const credit = text(suggestion.credit_column);
  return {
    date: text(suggestion.date_column),
    description: text(suggestion.description_column),
    kind: credit ? "two" : "one",
    amount: text(suggestion.amount_column),
    credit,
    debit: text(suggestion.debit_column),
    has_header: suggestion.has_header,
  };
}

type Cell = StatementColumns["rows"][number][number];

function amountOf(cell: (column: string) => Cell | undefined, { kind, amount, credit, debit }: ColumnValues) {
  if (kind === "one") return cell(amount)?.amount || undefined;
  const read = (column: string) => (cell(column)?.text.trim() ? cell(column)?.amount : 0);
  const [incoming, outgoing] = [read(credit), read(debit)];
  if (typeof incoming !== "number" || typeof outgoing !== "number") return undefined;
  if (outgoing === 0) return incoming > 0 ? incoming : undefined;
  return incoming === 0 ? -Math.abs(outgoing) : undefined;
}

export function exampleOf({ rows }: StatementColumns, values: ColumnValues) {
  const examples = rows.slice(values.has_header ? 1 : 0).map((row) => {
    const cell = (column: string) => (column ? row[Number(column)] : undefined);
    return {
      date: cell(values.date)?.date ?? undefined,
      description: cell(values.description)?.text.trim() || "Sem descrição",
      amount: amountOf(cell, values),
    };
  });
  return examples.find(({ date, amount }) => date && amount) ?? examples.at(0);
}
