import type { components } from "@/lib/api/schema";

export type Role = components["schemas"]["RoleDto"];

export const roles: Record<Role, { label: string; description: string }> = {
  owner: { label: "Titular", description: "Dono da conta. Acesso completo." },
  admin: {
    label: "Administrador",
    description: "Gerencia a conta e os membros. Não vê o financeiro, a menos que o titular libere.",
  },
  broker: {
    label: "Corretor",
    description: "Trabalha com clientes, negócios e imóveis. Não vê o financeiro, a menos que o titular libere.",
  },
  finance: { label: "Financeiro", description: "Cuida das finanças da conta." },
  assistant: { label: "Assistente", description: "Apoia o dia a dia. Não vê o financeiro." },
};

export const assignableRoles = ["assistant", "finance", "broker", "admin"] as const;
export type AssignableRole = (typeof assignableRoles)[number];

export const acceptsFinanceGrant = (role: Role) => role === "admin" || role === "broker";

export function roleOptions(isOwner: boolean, currentRole?: Role) {
  return assignableRoles
    .filter((role) => role !== "finance" || isOwner || currentRole === "finance")
    .map((role) => ({ value: role, ...roles[role] }));
}
