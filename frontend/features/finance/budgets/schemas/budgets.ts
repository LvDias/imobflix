import { z } from "zod";
import { requiredField } from "@/components/shared/messages";
import { amountSchema } from "../../shared/schemas/fields";

export const budgetSchema = z.object({ category: z.string().min(1, requiredField), amount: amountSchema });

export const reserveSchema = z.object({
  months: z
    .string()
    .trim()
    .min(1, requiredField)
    .refine(
      (months) => !months || (/^\d{1,2}$/.test(months) && Number(months) >= 1 && Number(months) <= 60),
      "Informe um número de 1 a 60.",
    )
    .transform(Number),
});
