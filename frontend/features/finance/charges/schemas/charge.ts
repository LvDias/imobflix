import { z } from "zod";
import { invalidDate, isValidDate } from "@/components/shared/business-date";
import { requiredField } from "@/components/shared/messages";
import type { components } from "@/lib/api/schema";
import { amountSchema, billingDaySchema, choiceSchema, dateSchema, nameSchema } from "../../shared/schemas/fields";
import type { ChargeFields } from "../api/charges";

type Schemas = components["schemas"];
type PaymentMethod = Schemas["PaymentMethodDto"];

export const paymentMethods: { value: PaymentMethod; label: string }[] = [
  { value: "pix", label: "Pix" },
  { value: "boleto", label: "Boleto" },
  { value: "transfer", label: "Transferência" },
  { value: "credit_card", label: "Cartão de crédito" },
  { value: "debit_card", label: "Cartão de débito" },
  { value: "cash", label: "Dinheiro" },
  { value: "other", label: "Outro" },
];

export const chargeSchema = z
  .object({
    name: nameSchema,
    amount: amountSchema,
    frequency: z.custom<Schemas["ChargeFrequencyDto"]>(),
    month: z.string(),
    due_day: billingDaySchema,
    notice_day: billingDaySchema,
    category: choiceSchema<string>(),
    subcategory: z.string(),
    payment_method: choiceSchema<PaymentMethod>(),
    card: z.string(),
    responsible: choiceSchema<string>(),
    paid_until: z.string().refine((date) => !date || isValidDate(date), invalidDate),
    notify: z.boolean(),
    enters_on_due: z.boolean(),
  })
  .refine(({ frequency, month }) => frequency === "monthly" || month, {
    path: ["month"],
    message: requiredField,
    when: () => true,
  })
  .refine(({ payment_method, card }) => payment_method !== "credit_card" || card, {
    path: ["card"],
    message: requiredField,
    when: () => true,
  })
  .transform(
    (fields): ChargeFields => ({
      ...fields,
      month: fields.frequency === "yearly" ? Number(fields.month) : null,
      subcategory: fields.subcategory || null,
      card: fields.payment_method === "credit_card" ? fields.card : null,
      paid_until: fields.paid_until || null,
    }),
  );

export const paymentSchema = z.object({ amount: amountSchema, date: dateSchema });
