import { z } from "zod";
import type { components } from "@/lib/api/schema";

type Chosen = components["schemas"]["ChosenOwnershipDto"];

// null in an individual account, where the field does not exist.
export const missingOwnership = "Diga quem trouxe este cliente.";
export const ownership = z.custom<Chosen | "" | null>();
export const requiredOwnership = ownership.refine((choice) => choice !== "", missingOwnership);
export const toOwnership = (choice: Chosen | "" | null) => choice || undefined;
