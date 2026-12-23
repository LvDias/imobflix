import { z } from "zod";
import { labelColors, type LabelColor } from "@/features/customers/shared/components/label-badge";
import { nameSchema } from "./stage";

export const maxLabels = 50;

export const colorOptions = Object.keys(labelColors) as LabelColor[];

export const labelSchema = z.object({
  name: nameSchema("Dê um nome à etiqueta."),
  color: z.enum(colorOptions),
});
