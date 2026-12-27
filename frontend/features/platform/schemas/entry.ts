import { z } from "zod";
import { requiredField } from "@/components/shared/messages";

const password = z.string().min(1, requiredField);

export const entrySchemas = {
  app: z.object({
    password,
    code: z.string().min(1, requiredField).regex(/^\d{6}$/, "Digite os 6 números do código."),
  }),
  recovery: z.object({ password, code: z.string().trim().min(1, requiredField) }),
};
