import { z } from "zod";
import { requiredField } from "@/components/shared/messages";
import type { EntryGroup } from "../../shared/amounts";
import type { Category } from "../../shared/api/use-catalog";
import { firstYear, lastYear } from "../../shared/periods";
import {
  amountSchema,
  billingDaySchema,
  choiceSchema,
  nameSchema,
  textSchema,
  unsignedBalanceSchema,
} from "../../shared/schemas/fields";

export type Risk = NonNullable<Category["risk"]>;

export const hasRisk = (group: string) => group === "investment" || group === "redemption";

const lastDigits = z
  .string()
  .trim()
  .refine((digits) => /^(\d{4})?$/.test(digits), "Informe só os 4 últimos dígitos.");

export const accountSchema = z.object({ name: nameSchema, bank: textSchema(60), last_digits: lastDigits });

export const cardSchema = z.object({
  name: nameSchema,
  limit: amountSchema,
  closing_day: billingDaySchema,
  due_day: billingDaySchema,
  last_digits: lastDigits,
});

export const categorySchema = z
  .object({ name: nameSchema, group: choiceSchema<EntryGroup>(), risk: z.custom<Risk | "">() })
  .refine(({ group, risk }) => !hasRisk(group) || risk, { path: ["risk"], message: requiredField });

export const subcategorySchema = z.object({ name: nameSchema, category: choiceSchema<string>() });

export const newBookSchema = z.object({
  kind: choiceSchema<"business" | "personal">(),
  name: nameSchema,
  left_out_categories: z.array(z.string()),
});

export const bookSchema = z.object({ name: nameSchema, member_ids: z.array(z.string()) });

export const openingBalanceSchema = (typedYears: number[]) =>
  z.object({
    year: z
      .string()
      .trim()
      .min(1, requiredField)
      .refine(
        (year) => !year || (/^\d{4}$/.test(year) && Number(year) >= firstYear && Number(year) <= lastYear),
        "Informe um ano válido.",
      )
      .refine(
        (year) => !typedYears.includes(Number(year)),
        "O saldo deste ano já foi informado. Feche e use Alterar na lista.",
      )
      .transform(Number),
    amount: unsignedBalanceSchema,
    sign: z.enum(["positive", "negative"]),
  });
