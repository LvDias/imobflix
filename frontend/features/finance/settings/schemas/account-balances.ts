import { z } from "zod";
import { businessDate } from "@/components/shared/business-date";
import { amountSchema, choiceSchema, dateSchema, unsignedBalanceSchema } from "../../shared/schemas/fields";

const pastDaySchema = dateSchema.refine((date) => date <= businessDate(), "Escolha um dia até hoje.");

export const accountBalanceSchema = (typedDays: string[]) =>
  z
    .object({
      date: pastDaySchema.refine(
        (date) => !typedDays.includes(date),
        "O saldo deste dia já foi informado. Use Alterar na lista.",
      ),
      amount: unsignedBalanceSchema,
      sign: z.enum(["positive", "negative"]),
    })
    .transform(({ date, amount, sign }) => ({ date, amount: sign === "negative" ? -amount : amount }));

export type BalanceInput = z.input<ReturnType<typeof accountBalanceSchema>>;
export type BalanceOutput = z.output<ReturnType<typeof accountBalanceSchema>>;

export const accountMoveSchema = z
  .object({
    sender: choiceSchema<string>(),
    receiver: choiceSchema<string>(),
    date: pastDaySchema,
    amount: amountSchema,
  })
  .refine(({ sender, receiver }) => sender !== receiver, {
    path: ["receiver"],
    message: "Escolha duas contas diferentes.",
  });
