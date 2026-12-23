import type { AccountKind } from "@/components/shared/account-kind";
import { roleLabels, type Role } from "@/components/shared/role-labels";

export type { Role };

export const roles: Record<Role, { label: string; description: string }> = {
  owner: { label: roleLabels.owner, description: "Dono da conta. Acesso completo." },
  admin: {
    label: roleLabels.admin,
    description: "Gerencia a conta e os membros. Não vê o financeiro, a menos que o titular libere.",
  },
  broker: {
    label: roleLabels.broker,
    description: "Trabalha com clientes, negócios e imóveis. Não vê o financeiro, a menos que o titular libere.",
  },
  finance: { label: roleLabels.finance, description: "Cuida das finanças da conta." },
  assistant: { label: roleLabels.assistant, description: "Apoia o dia a dia. Não vê o financeiro." },
};

export const assignableRoles = ["assistant", "finance", "broker", "admin"] as const;
export type AssignableRole = (typeof assignableRoles)[number];

export const acceptsFinanceGrant = (role: Role) => role === "admin" || role === "broker";

const agencyRoles: readonly AssignableRole[] = ["broker", "admin"];

export function roleOptions(kind: AccountKind, isOwner: boolean, currentRole?: Role) {
  return (kind === "agency" ? agencyRoles : assignableRoles)
    .filter((role) => role !== "finance" || isOwner || currentRole === "finance")
    .map((role) => ({ value: role, ...roles[role] }));
}
