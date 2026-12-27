import { z } from "zod";

const confirmed = z.boolean().refine(Boolean, "Marque se você viu isto. Se não viu, não aprove.");

export const approvalSchema = z.object({
  source: z.string().min(1, "Escolha uma opção."),
  confirms_registration: confirmed,
  confirms_name: confirmed,
  confirms_active: confirmed,
  confirms_card: confirmed,
});

export const reasonSchema = z
  .object({ reason: z.string().min(1, "Escolha um motivo."), message: z.string().trim() })
  .superRefine(({ reason, message }, context) => {
    // Characters as the API counts them, and not as JavaScript does.
    const length = [...message].length;
    if (reason === "other" && (length < 10 || length > 300)) {
      context.addIssue({ code: "custom", path: ["message"], message: "Escreva de 10 a 300 caracteres." });
    }
  });
