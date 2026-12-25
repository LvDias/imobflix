import { z } from "zod";
import { invalidDate, isValidDate } from "@/components/shared/business-date";
import { formatMoney, invalidMoney, parseMoney } from "@/components/shared/money";
import { formatDay } from "@/features/customers/shared/components/dates";
import { formatPercentage, parsePercentage, savedPercentage } from "@/features/customers/shared/schemas/fee";
import { text } from "@/features/customers/shared/schemas/text";
import type { Authorization, AuthorizationTerms, Purpose } from "../api/use-authorizations";
import { personId } from "../components/person-name";

const wholeFee = 1_000_000;

// `ended_on`: the last day already given to the one being corrected.
export const authorizationSchema = (ended_on?: string | null) =>
  z
    .object({
      signer_ids: z.array(z.string()).min(1, "Escolha quem deu a autorização."),
      given_to: text(120).refine(Boolean, "Informe a quem a autorização foi dada."),
      purpose: z.custom<Purpose | "">(),
      is_exclusive: z.custom<"yes" | "no" | "">(),
      exclusive_until: z.string(),
      starts_on: z.string().refine(isValidDate, invalidDate),
      term: z.custom<"date" | "no_end" | "">(),
      ends_on: z.string(),
      fee_kind: z.custom<"none" | "percentage" | "amount">(),
      fee: z.string(),
      file: z.custom<File | null>(),
    })
    // The choices are checked here too: a failure of z.custom would leave the rest unchecked until the next "Salvar".
    .superRefine(({ purpose, is_exclusive, exclusive_until, starts_on, term, ends_on, fee_kind, fee }, context) => {
      const refuse = (path: string, message: string) => context.addIssue({ code: "custom", path: [path], message });
      if (!purpose) refuse("purpose", "Escolha a finalidade.");
      if (!is_exclusive) refuse("is_exclusive", "Diga se a autorização é exclusiva.");
      if (!term) refuse("term", "Escolha a data do fim ou Prazo indeterminado.");
      const end = term === "date" ? ends_on : "";
      if (term === "date") {
        if (!isValidDate(ends_on)) refuse("ends_on", invalidDate);
        else if (ends_on < starts_on) refuse("ends_on", "O fim não pode ser antes do início.");
        else if (ended_on && ends_on < ended_on)
          refuse("ends_on", `O fim não pode ser antes do último dia, ${formatDay(ended_on)}.`);
      }
      if (is_exclusive === "yes" && exclusive_until) {
        if (!isValidDate(exclusive_until)) refuse("exclusive_until", invalidDate);
        else if (exclusive_until < starts_on) refuse("exclusive_until", "O fim da exclusividade não pode ser antes do início.");
        else if (end && exclusive_until > end)
          refuse("exclusive_until", "O fim da exclusividade não pode ser depois do fim da autorização.");
      }
      if (fee_kind === "amount" && parseMoney(fee) === undefined) refuse("fee", invalidMoney);
      if (fee_kind === "percentage") {
        const share = parsePercentage(fee);
        if (share === undefined) refuse("fee", "Use até 4 casas decimais, como 2,6.");
        else if (share > wholeFee) refuse("fee", "A porcentagem vai de 0 a 100.");
      }
    });

export type AuthorizationValues = z.infer<ReturnType<typeof authorizationSchema>>;

export function toValues(saved: Authorization | undefined, only: { signer?: string; purpose?: Purpose }): AuthorizationValues {
  if (!saved) {
    return {
      signer_ids: only.signer ? [only.signer] : [],
      given_to: "",
      purpose: only.purpose ?? "",
      is_exclusive: "",
      exclusive_until: "",
      starts_on: "",
      term: "",
      ends_on: "",
      fee_kind: "none",
      fee: "",
      file: null,
    };
  }
  const { fee_cents, fee_percentage } = saved;
  const hasAmount = typeof fee_cents === "number";
  return {
    signer_ids: saved.signers.map(personId),
    given_to: saved.given_to,
    purpose: saved.purpose,
    is_exclusive: saved.is_exclusive ? "yes" : "no",
    exclusive_until: saved.exclusive_until ?? "",
    starts_on: saved.starts_on,
    term: saved.ends_on ? "date" : "no_end",
    ends_on: saved.ends_on ?? "",
    fee_kind: hasAmount ? "amount" : fee_percentage ? "percentage" : "none",
    fee: hasAmount ? formatMoney(fee_cents) : savedPercentage(fee_percentage),
    file: null,
  };
}

// What a choice hides is not sent.
export function toTerms(values: AuthorizationValues): AuthorizationTerms {
  const { signer_ids, given_to, starts_on, fee_kind, fee } = values;
  const share = parsePercentage(fee);
  const is_exclusive = values.is_exclusive === "yes";
  return {
    signer_ids,
    given_to,
    purpose: values.purpose as Purpose,
    is_exclusive,
    exclusive_until: (is_exclusive && values.exclusive_until) || null,
    starts_on,
    ends_on: values.term === "date" ? values.ends_on : null,
    has_no_end: values.term === "no_end",
    fee_cents: fee_kind === "amount" ? parseMoney(fee) : null,
    fee_percentage:
      fee_kind === "percentage" && share !== undefined ? formatPercentage(share).replace(",", ".") : null,
  };
}
