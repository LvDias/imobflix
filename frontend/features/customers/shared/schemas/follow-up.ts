import { z } from "zod";
import { businessDate, invalidDate, isValidDate } from "@/components/shared/business-date";
import { recordKinds } from "./activity";
import { invalidTime, isValidTime, text } from "./text";

export const followUpSchema = z.object({
  action: z.string().trim().min(1, "Escreva o que precisa ser feito."),
  due_on: z.string().refine(isValidDate, invalidDate),
  due_time: z.string().refine((time) => !time || isValidTime(time), invalidTime),
  assignee_id: z.string().min(1, "Escolha o responsável."),
  contact_id: z.string().min(1, "Escolha um cliente."),
  deal_id: z.string(),
  property_id: z.string(),
  note: text(500),
});

// The API takes 200 characters, with the prefix of `visitAction`.
export const placeLength = 191;

export const visitSchema = followUpSchema.extend({
  action: z
    .string()
    .trim()
    .min(1, "Escolha um imóvel ou escreva o lugar da visita.")
    .refine((place) => [...place].length <= placeLength, `Use no máximo ${placeLength} caracteres.`),
  due_time: z.string().min(1, "Informe o horário da visita.").refine(isValidTime, invalidTime),
});

// Editing the text or the date of one that lost who was in charge does not ask for a person.
const unassigned = { assignee_id: z.string() };
export const unassignedSchema = followUpSchema.extend(unassigned);
export const unassignedVisitSchema = visitSchema.extend(unassigned);

export const resultKinds = recordKinds.filter((kind) => kind !== "proposal");

export const completionSchema = z.object({
  text: text(2000),
  kind: z.enum(resultKinds),
  visit_outcome: z.string(),
  another: z.boolean(),
});

export const visitResultSchema = (visitOn: string) =>
  completionSchema.extend({
    text: text(500),
    visit_outcome: z
      .string()
      .min(1, "Diga o que aconteceu com a visita.")
      .refine(
        (outcome) => outcome !== "happened" || visitOn <= businessDate(),
        "O dia desta visita ainda não chegou. Se ela já aconteceu, corrija a data antes.",
      ),
  });
