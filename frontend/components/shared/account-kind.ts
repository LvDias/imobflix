import type { components } from "@/lib/api/schema";
import { roleLabels } from "./role-labels";

export type AccountKind = components["schemas"]["WorkspaceKindDto"];
type Account = components["schemas"]["OwnWorkspaceDto"];
type User = components["schemas"]["CurrentUserDto"];

export const kindLabels: Record<AccountKind, string> = { individual: "Conta individual", agency: "Imobiliária" };

// What tells two accounts with the same name apart.
export const accountSummary = ({ kind, role, is_suspended }: Pick<Account, "kind" | "role" | "is_suspended">) =>
  [kindLabels[kind], roleLabels[role], is_suspended && "Suspensa"].filter(Boolean).join(" · ");

export const newAccounts: Record<AccountKind, { label: string; path: string }> = {
  agency: { label: "Criar imobiliária", path: "/criar-conta?tipo=imobiliaria" },
  individual: { label: "Criar conta individual", path: "/criar-conta?tipo=individual" },
};

// Each person owns one individual account at most, and the API refuses any other to the owner of a suspended one.
export function newAccountsFor({ workspaces = [], agency_creation_enabled }: User): AccountKind[] {
  if (workspaces.some(({ role, is_suspended }) => role === "owner" && is_suspended)) return [];
  const ownsIndividual = workspaces.some(({ kind, role }) => kind === "individual" && role === "owner");
  return [...(agency_creation_enabled ? (["agency"] as const) : []), ...(ownsIndividual ? [] : (["individual"] as const))];
}
