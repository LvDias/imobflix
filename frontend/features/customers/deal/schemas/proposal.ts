import { z } from "zod";
import { invalidDate, isValidDate } from "@/components/shared/business-date";
import { invalidMoney, parseMoney } from "@/components/shared/money";
import { text } from "@/features/customers/shared/schemas/text";

export type ProposalMode = "new" | "answer" | "edit";

const conditions = text(2000);

// `madeOn` is the day of the proposal. The amount, the conditions and the deadline of an answer are only of a counter-offer.
export const proposalSchema = (mode: ProposalMode, madeOn: string) =>
  z
    .object({
      status: z.string(),
      made_by: z.string(),
      amount: z.string(),
      text: z.string().trim(),
      valid_until: z.string(),
    })
    .superRefine(({ status, made_by, amount, text, valid_until }, context) => {
      const refuse = (path: string, message: string) => context.addIssue({ code: "custom", path: [path], message });
      if (mode === "new" && !made_by) refuse("made_by", "Diga quem fez a proposta.");
      if (mode === "answer" && !status) refuse("status", "Diga o que aconteceu com a proposta.");
      if (mode === "answer" && status !== "countered") return;
      if (!amount.trim()) refuse("amount", "Informe o valor da proposta.");
      else if (parseMoney(amount) === undefined) refuse("amount", invalidMoney);
      const { error } = conditions.safeParse(text);
      if (error?.issues[0]) refuse("text", error.issues[0].message);
      if (!valid_until) return;
      if (!isValidDate(valid_until)) refuse("valid_until", invalidDate);
      else if (valid_until < madeOn) refuse("valid_until", "O prazo não pode ser antes do dia da proposta.");
    });
