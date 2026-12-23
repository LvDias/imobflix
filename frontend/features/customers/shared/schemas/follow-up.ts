import { z } from "zod";
import { invalidDate, isValidDate } from "@/components/shared/business-date";
import { recordKinds } from "./activity";
import { invalidTime, isValidTime, text } from "./text";

export const followUpSchema = z.object({
  action: z.string().trim().min(1, "Escreva o que precisa ser feito."),
  due_on: z.string().refine(isValidDate, invalidDate),
  due_time: z.string().refine((time) => !time || isValidTime(time), invalidTime),
  assignee_id: z.string().min(1, "Escolha o responsável."),
  contact_id: z.string().min(1, "Escolha um cliente."),
  deal_id: z.string(),
});

// Editing the text or the date of one that lost who was in charge does not ask for a person.
export const unassignedSchema = followUpSchema.extend({ assignee_id: z.string() });

export const resultKinds = recordKinds.filter((kind) => kind !== "proposal");

export const completionSchema = z.object({
  text: text(2000),
  kind: z.enum(resultKinds),
  another: z.boolean(),
});
