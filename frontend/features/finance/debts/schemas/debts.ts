import { z } from "zod";
import { isValidDate } from "@/components/shared/business-date";
import { requiredField } from "@/components/shared/messages";
import { parseMoney } from "@/components/shared/money";
import type { components } from "@/lib/api/schema";
import { amountSchema, choiceSchema, dateSchema, nameSchema, textSchema } from "../../shared/schemas/fields";
import type { CardDebtFields, LoanFields } from "../api/debts";
import type { AssetFields } from "../api/net-worth";

const maxInstallments = 600;

const withDot = (rate: string) => rate.replace(",", ".");
const isRate = (rate: string) => /^\d{1,3}([.,]\d{1,4})?$/.test(rate) && Number(withDot(rate)) <= 100;
const rateSchema = z
  .string()
  .trim()
  .refine((rate) => !rate || isRate(rate), "Informe uma taxa de 0 a 100%, com até 4 casas decimais.");

const countSchema = (least: number, problem: string) =>
  z
    .string()
    .trim()
    .min(1, requiredField)
    .refine(
      (count) => !count || (/^\d{1,3}$/.test(count) && Number(count) >= least && Number(count) <= maxInstallments),
      problem,
    )
    .transform(Number);

export const cardDebtSchema = z
  .object({
    name: nameSchema,
    card: z.string(),
    balance: amountSchema,
    monthly_rate: rateSchema.min(1, requiredField).transform(withDot),
    monthly_payment: amountSchema,
  })
  .transform((fields): CardDebtFields => ({ ...fields, card: fields.card || null }));

export const extraSchema = z.object({
  extra: z
    .string()
    .transform((text) => (text.trim() && parseMoney(text) !== 0 ? text : null))
    .pipe(amountSchema.nullable()),
});

// The last day of a short month may stand for a later day of the others: 28/02 may be day 28, 29, 30 or 31.
export function dueDaysFrom(date: string) {
  if (!isValidDate(date)) return [];
  const [year, month, day] = date.split("-").map(Number);
  const last = new Date(Date.UTC(year, month, 0)).getUTCDate();
  return day === last ? [28, 29, 30, 31].filter((dueDay) => last < 31 && dueDay >= day).map(String) : [];
}

export const loanSchema = z
  .object({
    name: nameSchema,
    installment: amountSchema,
    total_installments: countSchema(1, "Informe de 1 a 600 parcelas."),
    paid_installments: countSchema(0, "Informe um número de 0 a 600."),
    next_due_on: dateSchema,
    due_day: z.string(),
    monthly_rate: rateSchema.transform((rate) => withDot(rate) || null),
  })
  .refine(({ paid_installments, total_installments }) => !(total_installments >= 1) || paid_installments <= total_installments, {
    path: ["paid_installments"],
    message: "Não pode passar do total de parcelas.",
  })
  .refine(({ next_due_on, due_day }) => !dueDaysFrom(next_due_on).length || dueDaysFrom(next_due_on).includes(due_day), {
    path: ["due_day"],
    message: "Escolha o dia do vencimento.",
  })
  .transform(
    ({ due_day, ...fields }): LoanFields =>
      dueDaysFrom(fields.next_due_on).length ? { ...fields, due_day: Number(due_day) } : fields,
  );

export const loanPaymentSchema = z.object({ amount: amountSchema, date: dateSchema, category: choiceSchema<string>() });

export const assetSchema = z
  .object({
    name: nameSchema,
    kind: choiceSchema<components["schemas"]["AssetKindDto"]>(),
    value: amountSchema,
    valued_on: dateSchema,
    note: textSchema(2000),
  })
  .transform((fields): AssetFields => ({ ...fields, note: fields.note || null }));
