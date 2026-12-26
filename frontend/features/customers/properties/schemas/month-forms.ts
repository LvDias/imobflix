import { z } from "zod";
import { businessDate, isValidDate } from "@/components/shared/business-date";
import { invalidMoney, parseMoney } from "@/components/shared/money";
import type { ControlChoices, ControlStart, DeductionReason, FeeKind, MonthAmounts, MonthDetail, RecordKind } from "./month";

export type RecordValues = {
  day: string;
  landlord: string;
  reason: DeductionReason | "";
  feeKind: FeeKind;
  amount: string;
  lateCharges: string;
  confirmsAdvance: boolean;
};

export type NewRecord = {
  kind: RecordKind;
  on: string;
  amount: number;
  lateCharges: number;
  landlord: string | null;
  reason: DeductionReason | FeeKind | null;
  confirmsAdvance: boolean;
};

// The rent is paid, and only a penalty or interest may still come in.
export const takesOnlyLateCharges = (kind: RecordKind, { missing }: MonthDetail) => kind === "receipt" && missing === 0;

const zero = "Informe um valor maior que zero.";

export const recordSchema = (kind: RecordKind, month: MonthDetail) =>
  z.custom<RecordValues>().superRefine((values, context) => {
    const refuse = (field: keyof RecordValues, message: string) =>
      context.addIssue({ code: "custom", path: [field], message });
    if (!isValidDate(values.day)) refuse("day", "Informe o dia.");
    else if (values.day > businessDate()) refuse("day", "Use hoje ou um dia que já passou.");
    if (kind === "transfer" && !values.landlord) refuse("landlord", "Escolha para quem.");
    if (kind === "deduction" && !values.reason) refuse("reason", "Escolha o motivo do desconto.");

    const charges = kind === "receipt" && values.lateCharges.trim() ? parseMoney(values.lateCharges) : 0;
    if (charges === undefined) refuse("lateCharges", invalidMoney);
    if (takesOnlyLateCharges(kind, month)) {
      if (charges === 0) refuse("lateCharges", "Informe a multa e os juros.");
      return;
    }
    const amount = parseMoney(values.amount);
    if (!values.amount.trim()) refuse("amount", "Informe o valor.");
    else if (amount === undefined) refuse("amount", invalidMoney);
    else if (amount === 0 && !charges) refuse("amount", zero);
    else if (kind === "receipt" && amount > month.missing) {
      refuse("amount", "Passa do que falta neste mês. Se houver multa e juros, informe ao lado.");
    }
  });

export function toRecord(kind: RecordKind, month: MonthDetail, values: RecordValues): NewRecord {
  return {
    kind,
    on: values.day,
    amount: takesOnlyLateCharges(kind, month) ? 0 : (parseMoney(values.amount) ?? 0),
    lateCharges: kind === "receipt" ? (parseMoney(values.lateCharges) ?? 0) : 0,
    landlord: kind === "transfer" ? values.landlord : null,
    reason: kind === "deduction" ? values.reason || null : kind === "fee" ? values.feeKind : null,
    confirmsAdvance: values.confirmsAdvance,
  };
}

export type AmountValues = Record<keyof MonthAmounts, string> & { confirmsLower: boolean };

export const amountsSchema = (month: MonthDetail) =>
  z.custom<AmountValues>().superRefine((values, context) => {
    const refuse = (field: keyof AmountValues, message: string) =>
      context.addIssue({ code: "custom", path: [field], message });
    const { rent, fee, ...charges } = toAmounts(month, values);
    if (rent === undefined) refuse("rent", invalidMoney);
    else if (rent === 0) refuse("rent", "Para não cobrar nada, use Dispensar o mês.");
    if (charges.condominium === undefined) refuse("condominium", invalidMoney);
    if (charges.propertyTax === undefined) refuse("propertyTax", invalidMoney);
    if (fee === undefined) refuse("fee", invalidMoney);
    else if (rent && fee > rent) refuse("fee", "A taxa não pode passar do aluguel do mês.");
  });

// Undefined where what was typed is not an amount, which the schema refuses.
export function toAmounts({ amounts }: MonthDetail, values: AmountValues) {
  return {
    rent: parseMoney(values.rent),
    condominium: amounts.condominium === null ? null : parseMoney(values.condominium),
    propertyTax: amounts.propertyTax === null ? null : parseMoney(values.propertyTax),
    fee: parseMoney(values.fee),
  };
}

export type ControlValues = {
  month: string;
  year: string;
  charges: NonNullable<ControlChoices["charges"]> | "";
  condominium: NonNullable<ControlChoices["condominium"]> | "";
  propertyTax: NonNullable<ControlChoices["propertyTax"]> | "";
  payersFrom: string;
};

export const hasOtherPayers = (start: ControlStart, values: Pick<ControlValues, "condominium" | "propertyTax">) =>
  start.isOn && (values.condominium !== (start.condominium ?? "") || values.propertyTax !== (start.propertyTax ?? ""));

export const controlSchema = ({ hasCondominium, hasPropertyTax }: ControlStart) =>
  z.custom<ControlValues>().superRefine((values, context) => {
    const require = (field: keyof ControlValues, message: string) => {
      if (!values[field]) context.addIssue({ code: "custom", path: [field], message });
    };
    require("month", "Informe o mês.");
    require("charges", "Escolha de qual mês é o aluguel.");
    if (hasCondominium) require("condominium", "Escolha quem paga o condomínio.");
    if (hasPropertyTax) require("propertyTax", "Escolha quem paga o IPTU.");
  });

export function toControl(start: ControlStart, values: ControlValues): ControlChoices {
  const { hasCondominium, hasPropertyTax } = start;
  return {
    firstMonth: `${values.year}-${values.month}`,
    charges: values.charges || null,
    condominium: (hasCondominium && values.condominium) || null,
    propertyTax: (hasPropertyTax && values.propertyTax) || null,
    payersFrom: hasOtherPayers(start, values) ? values.payersFrom : null,
  };
}
