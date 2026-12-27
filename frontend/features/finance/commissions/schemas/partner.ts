import { z } from "zod";
import { requiredField } from "@/components/shared/messages";
import { formatPercentage, parsePercentage, percentageOf, wholePercentage } from "@/components/shared/percentage";
import { amountSchema, textSchema } from "../../shared/schemas/fields";
import type { PartnerFields } from "../api/commissions";
import { always, entryDateSchema } from "./confirmation";

export type Typed = "percentage" | "amount";
type TypedShare = { typed: Typed; percentage: string; amount: string };

export function readShare(
  { typed, percentage, amount }: TypedShare,
  commission: number,
): { cents: number; problem?: undefined } | { problem: string } {
  if (typed === "amount") {
    const { data, error } = amountSchema.safeParse(amount);
    if (data === undefined) return { problem: error?.issues[0].message ?? requiredField };
    return data > commission ? { problem: "A parte do parceiro não pode passar do valor da comissão." } : { cents: data };
  }
  if (!percentage.trim()) return { problem: requiredField };
  const share = parsePercentage(percentage);
  if (share === undefined) return { problem: "Use até 4 casas decimais, como 33,3333." };
  if (share === 0 || share > wholePercentage) return { problem: "Informe uma porcentagem acima de 0 e até 100." };
  const cents = percentageOf(share, commission);
  return cents === 0 ? { problem: "Esta porcentagem dá menos de um centavo." } : { cents };
}

const shareRule = (field: Typed, commission: number) => ({
  check: (values: TypedShare) => values.typed !== field || !readShare(values, commission).problem,
  params: {
    path: [field],
    error: ({ input }: { input?: unknown }) => readShare(input as TypedShare, commission).problem,
    when: always,
  },
});

export function partnerSchema(commission: number) {
  const [byPercentage, byAmount] = [shareRule("percentage", commission), shareRule("amount", commission)];
  return z
    .object({
      name: textSchema(120).min(1, requiredField),
      creci: textSchema(20)
        .min(1, requiredField)
        .refine(
          (number) => !number || /^(?=.*\d)[a-z\d ./-]+$/i.test(number),
          "Número do CRECI inválido. Digite como está na carteira do parceiro.",
        ),
      creci_state: z.string().min(1, "Escolha o estado do CRECI."),
      typed: z.custom<Typed>(),
      percentage: z.string(),
      amount: z.string(),
      category: z.string().min(1, "Escolha uma categoria."),
      date: entryDateSchema,
    })
    .refine(byPercentage.check, byPercentage.params)
    .refine(byAmount.check, byAmount.params)
    .transform(({ typed, percentage, amount, ...fields }): PartnerFields =>
      typed === "percentage"
        ? { ...fields, percentage: formatPercentage(parsePercentage(percentage) ?? 0).replace(",", ".") }
        : { ...fields, amount: amountSchema.parse(amount) },
    );
}

export type PartnerInput = z.input<ReturnType<typeof partnerSchema>>;

export const passingSchema = z.object({
  date: entryDateSchema,
  account: z.string().transform((account) => account || null),
});
