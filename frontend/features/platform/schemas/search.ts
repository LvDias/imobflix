import { z } from "zod";
import { requiredField } from "@/components/shared/messages";

export const searchSchema = z.object({
  state: z.string().min(1, requiredField),
  number: z.string().trim().min(1, requiredField),
});
