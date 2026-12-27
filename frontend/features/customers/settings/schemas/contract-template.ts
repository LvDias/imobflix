import { z } from "zod";

export const maxTemplates = 50;
export const maxName = 80;
const maxText = 30_000;

export const templateSchema = z.object({
  name: z
    .string()
    .trim()
    .refine(Boolean, "Dê um nome ao modelo.")
    .refine((name) => [...name].length <= maxName, `Use até ${maxName} caracteres.`),
  kind: z.enum(["contract", "authorization"]),
  text: z
    .string()
    .trim()
    .refine(Boolean, "Escreva ou cole o texto do modelo.")
    .refine((text) => [...text].length <= maxText, "Use até 30.000 caracteres."),
});

export const copyName = (name: string) => [...`Cópia de ${name}`].slice(0, maxName).join("");
