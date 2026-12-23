import type { components } from "@/lib/api/schema";
import { roleLabels } from "./role-labels";

export type AccountKind = components["schemas"]["WorkspaceKindDto"];
type Account = components["schemas"]["OwnWorkspaceDto"];

export const kindLabels: Record<AccountKind, string> = { individual: "Conta individual", agency: "Imobiliária" };

// What tells two accounts with the same name apart.
export const accountSummary = ({ kind, role }: Pick<Account, "kind" | "role">) =>
  `${kindLabels[kind]} · ${roleLabels[role]}`;
