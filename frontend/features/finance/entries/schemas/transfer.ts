import { z } from "zod";
import { requiredField } from "@/components/shared/messages";
import { amountSchema, dateSchema, textSchema } from "../../shared/schemas/fields";
import type { EntryStatus } from "../api/entries";
import { statusFor } from "../options";
import { noteSchema } from "./entry";

export const parts = ["sender", "receiver", "expense"] as const;
export type Part = (typeof parts)[number];

const always = () => true;
const text = z.string();
const partDescription = textSchema(200);

const fields = z.object({
  amount: amountSchema,
  date: dateSchema,
  status: z.custom<EntryStatus | "">(),
  description: partDescription,
  separate: z.boolean(),
  note: noteSchema,
  sender_book: text,
  sender_category: text,
  sender_subcategory: text,
  sender_account: text,
  sender_description: partDescription,
  receiver_book: text,
  receiver_category: text,
  receiver_subcategory: text,
  receiver_account: text,
  receiver_description: partDescription,
  expense_book: text,
  expense_category: text,
  expense_subcategory: text,
  expense_account: text,
  expense_description: partDescription,
});

const withParts = parts.reduce(
  (schema, part) =>
    schema
      .refine((values) => !values[`${part}_book`] || values[`${part}_category`], {
        path: [`${part}_category`],
        message: "Escolha uma categoria.",
        when: always,
      })
      .refine(
        (values) => !values.separate || !values[`${part}_book`] || values[`${part}_description`]?.trim(),
        { path: [`${part}_description`], message: requiredField, when: always },
      ),
  fields,
);

export const transferSchema = withParts
  .refine(({ separate, description }) => separate || description?.trim(), {
    path: ["description"],
    message: requiredField,
    when: always,
  })
  .refine(({ sender_book, receiver_book }) => sender_book !== receiver_book, {
    path: ["receiver_book"],
    message:
      "Escolha dois livros diferentes. Mover dinheiro entre contas do mesmo livro não muda seus totais.",
    when: always,
  })
  .transform((values) => ({
    ...values,
    status: statusFor({ status: values.status, date: values.date, source: "" }),
    note: values.note || null,
  }));

export type TransferInput = z.input<typeof transferSchema>;
export type TransferOutput = z.output<typeof transferSchema>;

const emptyPart = { category: "", subcategory: "", account: "", description: "" };

export type PartInput = { book: string } & Partial<typeof emptyPart>;

const named = <Name extends Part>(part: Name, values: PartInput) =>
  Object.fromEntries(
    Object.entries({ ...emptyPart, ...values }).map(([field, value]) => [`${part}_${field}`, value]),
  ) as Pick<TransferInput, `${Name}_${"book" | "category" | "subcategory" | "account" | "description"}`>;

export function transferInput(
  values: Pick<TransferInput, "amount" | "date" | "status" | "description"> & Partial<Pick<TransferInput, "separate" | "note">>,
  sides: Partial<Record<Part, PartInput>>,
): TransferInput {
  const none = { book: "" };
  return {
    separate: false,
    note: "",
    ...values,
    ...named("sender", sides.sender ?? none),
    ...named("receiver", sides.receiver ?? none),
    ...named("expense", sides.expense ?? none),
  };
}

export const sideOf = (values: TransferOutput, part: Part) => ({
  category: values[`${part}_category`],
  subcategory: values[`${part}_subcategory`] || null,
  account: values[`${part}_account`] || null,
});

export const transferFieldNames = Object.fromEntries([
  ["book", "receiver_book"],
  ...parts.flatMap((part) =>
    ["book", "category", "subcategory", "account"].map((field) => [`${part}.${field}`, `${part}_${field}`]),
  ),
]) as Record<string, string>;
