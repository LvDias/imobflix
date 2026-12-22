import { z } from "zod";

export const text = (max: number) =>
  z
    .string()
    .trim()
    .refine((value) => [...value].length <= max, `Use no máximo ${max.toLocaleString("pt-BR")} caracteres.`);

export const invalidTime = "Informe um horário válido.";
export const isValidTime = (time: string) => /^([01]\d|2[0-3]):[0-5]\d$/.test(time);
