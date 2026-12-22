import { z } from "zod";
import { businessDate } from "@/components/shared/business-date";
import { dateSchema } from "../../shared/schemas/fields";

export const paymentSchema = z.object({
  account: z.string().min(1, "Escolha uma conta bancária."),
  date: dateSchema.refine((date) => date <= businessDate(), {
    message: "Informe a data em que a fatura foi paga, até hoje.",
    when: ({ issues }) => issues.length === 0,
  }),
});
