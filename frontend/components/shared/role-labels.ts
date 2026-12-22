import type { components } from "@/lib/api/schema";

export type Role = components["schemas"]["RoleDto"];

export const roleLabels: Record<Role, string> = {
  owner: "Titular",
  admin: "Administrador",
  broker: "Corretor",
  finance: "Financeiro",
  assistant: "Assistente",
};
