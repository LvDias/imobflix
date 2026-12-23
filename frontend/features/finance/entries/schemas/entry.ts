import { z } from "zod";
import { requiredField } from "@/components/shared/messages";
import type { EntryGroup } from "../../shared/amounts";
import { amountSchema, dateSchema, textSchema } from "../../shared/schemas/fields";
import type { EntryStatus, Frequency, PaymentMethod } from "../api/entries";
import { isTooLow, maxInstallments, minInstallments, readInstallments, tooLowText } from "../installments";
import { accountIn, cardIn, statusFor } from "../options";

const descriptionMax = 200;

export const descriptionSchema = textSchema(descriptionMax).min(1, requiredField);
export const noteSchema = textSchema(2000);
export const categorySchema = z.string().min(1, "Escolha uma categoria.");

const always = () => true;
const suffixLength = (count: number) => ` (${count}/${count})`.length;

export const entrySchema = z
  .object({
    type: z.custom<EntryGroup>(),
    amount: amountSchema,
    description: descriptionSchema,
    category: categorySchema,
    source: z.string(),
    date: dateSchema,
    status: z.custom<EntryStatus | "">(),
    subcategory: z.string(),
    payment_method: z.custom<PaymentMethod>(),
    split: z.boolean(),
    installments: z.string(),
    frequency: z.custom<Frequency>(),
    note: noteSchema,
  })
  .refine(({ split, installments }) => !split || readInstallments(installments), {
    path: ["installments"],
    message: `Informe de ${minInstallments} a ${maxInstallments} parcelas.`,
    when: always,
  })
  .refine(
    ({ split, installments, amount }) => {
      const count = readInstallments(installments);
      return !split || !count || typeof amount !== "number" || !isTooLow(amount, count);
    },
    {
      path: ["installments"],
      error: ({ input }) => tooLowText(Number((input as { installments: string }).installments)),
      when: always,
    },
  )
  .refine(
    ({ split, installments, description }) => {
      const count = readInstallments(installments);
      return !split || !count || [...description].length + suffixLength(count) <= descriptionMax;
    },
    {
      path: ["description"],
      message: "Encurte a descrição: o número da parcela entra no fim dela.",
      when: always,
    },
  )
  .transform(({ type, source, split, installments, status, ...fields }) => {
    const card = cardIn(source);
    return {
      type,
      installments: split ? (readInstallments(installments) ?? null) : null,
      fields: {
        ...fields,
        subcategory: fields.subcategory || null,
        note: fields.note || null,
        account: accountIn(source),
        card,
        payment_method: card ? ("credit_card" as const) : fields.payment_method,
        status: statusFor({ status, date: fields.date, source }),
      },
    };
  });

export type EntryInput = z.input<typeof entrySchema>;
export type EntryOutput = z.output<typeof entrySchema>;

export const linkedEntrySchema = z.object({ category: categorySchema, subcategory: z.string(), note: noteSchema });

export const settlementSchema = z.object({ date: dateSchema });
