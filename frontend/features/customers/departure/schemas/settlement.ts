import { z } from "zod";
import { invalidMoney, parseMoney } from "@/components/shared/money";
import { formatPercentage, parsePercentage } from "@/features/customers/shared/schemas/fee";
import type { components } from "@/lib/api/schema";

export const commissionShape = { kind: z.enum(["", "amount", "percentage"]), amount: z.string(), percentage: z.string() };
export type CommissionValues = z.infer<z.ZodObject<typeof commissionShape>>;
export const noCommission: CommissionValues = { kind: "", amount: "", percentage: "" };

const wholeFee = 1_000_000;

export function checkCommission({ kind, amount, percentage }: CommissionValues, context: z.RefinementCtx) {
  const refuse = (path: string, message: string) => context.addIssue({ code: "custom", path: [path], message });
  if (!kind) refuse("kind", "Escolha valor ou porcentagem.");
  if (kind === "amount" && !parseMoney(amount)) refuse("amount", invalidMoney);
  if (kind !== "percentage") return;
  const share = parsePercentage(percentage);
  if (share === undefined) refuse("percentage", "Use até 4 casas decimais, como 2,6.");
  else if (share === 0 || share > wholeFee) refuse("percentage", "Use mais de 0 e até 100.");
}

export function toCommissionBody({ kind, amount, percentage }: CommissionValues): components["schemas"]["FeeBody"] {
  if (kind === "amount") return { amount_cents: parseMoney(amount) ?? 0 };
  return { percentage: formatPercentage(parsePercentage(percentage) ?? 0).replace(",", ".") };
}

export const commissionSchema = z.object(commissionShape).superRefine(checkCommission);

const reason = z.string().trim().min(1, "Conte o motivo.").max(500, "Use até 500 caracteres.");
export const contestSchema = (asksCommission: boolean) =>
  z.object({ reason, ...commissionShape }).superRefine((values, context) => {
    if (asksCommission) checkCommission(values, context);
  });
