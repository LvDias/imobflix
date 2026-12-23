import { z } from "zod";
import { requiredField } from "@/components/shared/messages";
import { parseMoney } from "@/components/shared/money";
import type { components } from "@/lib/api/schema";
import { amountSchema, choiceSchema, dateSchema, nameSchema, textSchema } from "../../shared/schemas/fields";
import type { CardDebtFields } from "../api/debts";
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

export const loanSchema = z
  .object({
    name: nameSchema,
    installment: amountSchema,
    total_installments: countSchema(1, "Informe de 1 a 600 parcelas."),
    paid_installments: countSchema(0, "Informe um número de 0 a 600."),
    next_due_on: dateSchema,
    monthly_rate: rateSchema.transform((rate) => withDot(rate) || null),
  })
  .refine(({ paid_installments, total_installments }) => !(total_installments >= 1) || paid_installments <= total_installments, {
    path: ["paid_installments"],
    message: "Não pode passar do total de parcelas.",
  });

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
