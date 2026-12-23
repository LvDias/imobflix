import { z } from "zod";
import { invalidDate, isValidDate } from "@/components/shared/business-date";
import { requiredField } from "@/components/shared/messages";
import { invalidMoney, parseMoney } from "@/components/shared/money";

const maxCents = 99_999_999_999;

const hasMinus = (text: string) => /^(R\$)?[-−]/i.test(text.replace(/\s/g, ""));

function amountProblem(text: string, cents: number | undefined) {
  if (!text.trim()) return requiredField;
  if (cents === 0 || hasMinus(text)) return "Informe um valor maior que zero.";
  return limitProblem(cents);
}

function balanceProblem(text: string, cents: number | undefined) {
  if (!text.trim()) return requiredField;
  if (hasMinus(text)) return "Informe o valor sem o sinal e escolha Negativo.";
  return limitProblem(cents);
}

function limitProblem(cents: number | undefined) {
  if (cents === undefined) return invalidMoney;
  return cents > maxCents ? "Este valor passa do limite." : undefined;
}

const moneySchema = (problem: (text: string, cents: number | undefined) => string | undefined) =>
  z.string().transform((text, context) => {
    const cents = parseMoney(text);
    const message = problem(text, cents);
    if (cents !== undefined && !message) return cents;
    context.addIssue({ code: "custom", message });
    return z.NEVER;
  });

export const amountSchema = moneySchema(amountProblem);
export const unsignedBalanceSchema = moneySchema(balanceProblem);

export const textSchema = (max: number) =>
  z
    .string()
    .trim()
    .refine((value) => [...value].length <= max, `Use até ${max.toLocaleString("pt-BR")} caracteres.`);

export const noteSchema = textSchema(2000);

export const nameSchema = textSchema(60).min(1, requiredField);

export const dateSchema = z.string().min(1, requiredField).refine((date) => !date || isValidDate(date), invalidDate);

export const choiceSchema = <Id extends string>() =>
  z.custom<Id | "">().transform((value, context) => {
    if (value) return value as Id;
    context.addIssue({ code: "custom", message: requiredField });
    return z.NEVER;
  });

export const billingDaySchema = z
  .string()
  .trim()
  .min(1, requiredField)
  .refine((day) => !day || (/^\d{1,2}$/.test(day) && Number(day) >= 1 && Number(day) <= 31), "Informe um dia de 1 a 31.")
  .transform(Number);
