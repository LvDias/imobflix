import { z } from "zod";
import { invalidDate, isValidDate } from "@/components/shared/business-date";
import { invalidMoney, parseMoney } from "@/components/shared/money";
import { localDateTime } from "../components/dates";
import { invalidTime, isValidTime, text } from "./text";

export const recordKinds = ["call", "message", "visit", "proposal", "note"] as const;
export type RecordKind = (typeof recordKinds)[number];

export const recordKindLabels: Record<RecordKind, string> = {
  call: "Ligação",
  message: "Mensagem",
  visit: "Visita",
  proposal: "Proposta",
  note: "Anotação",
};

export const activitySchema = z
  .object({
    kind: z.enum(recordKinds),
    date: z.string().refine(isValidDate, invalidDate),
    time: z.string().refine(isValidTime, invalidTime),
    amount: z.string(),
    text: text(2000),
  })
  .superRefine(({ kind, date, time, amount, text }, context) => {
    const now = localDateTime();
    if (`${date} ${time}` > `${now.date} ${now.time}`) {
      context.addIssue({ code: "custom", path: ["date"], message: "Use uma data que já passou." });
    }
    if (kind === "proposal" && amount.trim() && parseMoney(amount) === undefined) {
      context.addIssue({ code: "custom", path: ["amount"], message: invalidMoney });
    }
    if (kind === "note" && !text) {
      context.addIssue({ code: "custom", path: ["text"], message: "Escreva a anotação." });
    }
  });
