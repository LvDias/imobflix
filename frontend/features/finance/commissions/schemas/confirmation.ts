import { z } from "zod";
import { invalidDate, isValidDate } from "@/components/shared/business-date";
import { isTooLow, maxInstallments, readInstallments, tooLowText } from "../../shared/installments";
import { lastYear } from "../../shared/periods";
import { amountSchema, dateSchema } from "../../shared/schemas/fields";
import type { Confirmation } from "../api/commissions";

export const readTimes = (text: string) => readInstallments(text, 1);

export const always = () => true;
export const entryDateSchema = dateSchema.refine((date) => !isValidDate(date) || Number(date.slice(0, 4)) <= lastYear, invalidDate);

export const confirmationSchema = z
  .object({
    book: z.string(),
    amount: amountSchema,
    category: z.string().min(1, "Escolha uma categoria."),
    installments: z.string(),
    date: entryDateSchema,
    parts: z.array(z.object({ date: entryDateSchema, amount: amountSchema })),
  })
  .refine(({ installments }) => readTimes(installments), {
    path: ["installments"],
    message: `Informe de 1 a ${maxInstallments}.`,
    when: always,
  })
  .refine(
    ({ installments, amount }) => {
      const count = readTimes(installments);
      return !count || typeof amount !== "number" || !isTooLow(amount, count);
    },
    {
      path: ["installments"],
      error: ({ input }) => tooLowText(Number((input as { installments: string }).installments)),
      when: always,
    },
  )
  .transform(({ book, amount, category, date, installments, parts }, context): Confirmation => {
    const choices = { book, amount, category };
    const count = readTimes(installments);
    if (count === 1) return { ...choices, date, installments: 1 };
    if (count === parts.length) return { ...choices, parts };
    const message = `As parcelas não estão divididas em ${count}. Digite o número de novo.`;
    context.addIssue({ code: "custom", path: ["installments"], message });
    return z.NEVER;
  });

export type ConfirmationInput = z.input<typeof confirmationSchema>;

export function differenceOf({ amount, parts }: Confirmation) {
  if (!parts) return undefined;
  const sum = parts.reduce((total, part) => total + part.amount, 0);
  return sum === amount ? undefined : { sum, amount };
}
