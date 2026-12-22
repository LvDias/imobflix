import { z } from "zod";
import { invalidDate, isValidDate } from "@/components/shared/business-date";
import { requiredField } from "@/components/shared/messages";
import { invalidMoney, parseMoney } from "@/components/shared/money";

const maxCents = 99_999_999_999;

function amountProblem(text: string, cents: number | undefined) {
  if (!text.trim()) return requiredField;
  if (cents === 0 || /^(R\$)?[-−]/i.test(text.replace(/\s/g, ""))) return "Informe um valor maior que zero.";
  if (cents === undefined) return invalidMoney;
  return cents > maxCents ? "Este valor passa do limite." : undefined;
}

export const amountSchema = z.string().transform((text, context) => {
  const cents = parseMoney(text);
  const message = amountProblem(text, cents);
  if (cents !== undefined && !message) return cents;
  context.addIssue({ code: "custom", message });
  return z.NEVER;
});

export const dateSchema = z.string().min(1, requiredField).refine((date) => !date || isValidDate(date), invalidDate);
