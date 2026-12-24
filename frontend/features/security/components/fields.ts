import { z } from "zod";
import { requiredField } from "@/components/shared/messages";
import { ApiError } from "@/lib/api/client";

export const currentPasswordSchema = z.string().min(1, requiredField);
export const codeSchema = z
  .string()
  .min(1, requiredField)
  .regex(/^\d{6}$/, "Digite os 6 números do código.");
export const secondStepSchemas = {
  app: z.object({ current_password: currentPasswordSchema, code: codeSchema }),
  recovery: z.object({ current_password: currentPasswordSchema, code: z.string().trim().min(1, requiredField) }),
};
export const addressSchemas = {
  email: z
    .string()
    .trim()
    .regex(/^[^\s@]+@[^\s@]+\.[^\s@]+$/, "Informe um e-mail válido, como nome@exemplo.com."),
  phone: z.string().regex(/^\(\d{2}\) 9\d{4}-\d{4}$/, "Informe um celular do Brasil com DDD."),
};

export function refusedField(error: unknown) {
  if (!(error instanceof ApiError) || error.status !== 422 || !error.detail?.field) return undefined;
  return { field: error.detail.field, message: error.detail.message };
}
