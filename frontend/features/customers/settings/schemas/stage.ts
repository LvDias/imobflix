import { z } from "zod";
import type { Stage } from "@/features/customers/shared/api/use-stages";

export const maxStages = 20;

export const isFixed = ({ kind }: Pick<Stage, "kind">) => kind === "new" || kind === "closed" || kind === "lost";

export const nameSchema = (empty: string) =>
  z
    .string()
    .trim()
    .refine(Boolean, empty)
    .refine((name) => [...name].length <= 40, "Use até 40 caracteres.");

export const stageSchema = z.object({ text: nameSchema("Dê um nome à etapa.") });
