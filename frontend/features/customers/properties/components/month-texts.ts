import { CircleAlert, CircleCheck, CircleOff, Clock } from "lucide-react";
import { formatMoney } from "@/components/shared/money";
import type { Status } from "@/components/shared/status-badge";
import { formatDay } from "@/features/customers/shared/components/dates";
import type {
  DeductionReason,
  FeeKind,
  MonthAmounts,
  MonthChange,
  MonthDetail,
  MonthRecord,
  MonthSummary,
  RecordKind,
} from "../schemas/month";

export const reais = (cents: number) => `R$ ${formatMoney(cents)}`;

const inWords = (options: Intl.DateTimeFormatOptions) => {
  const format = new Intl.DateTimeFormat("pt-BR", { ...options, timeZone: "UTC" });
  return (day: string) => format.format(new Date(day));
};
const weekday = inWords({ weekday: "long" });

// "janeiro de 2027", from "2027-01".
export const monthText = inWords({ month: "long", year: "numeric" });
export const monthTitle = (month: string) => monthText(month).replace(/^./, (first) => first.toUpperCase());

export function moveMonth(month: string, by: number) {
  const date = new Date(month);
  date.setUTCMonth(date.getUTCMonth() + by);
  return date.toISOString().slice(0, 7);
}

export const situations: Record<MonthSummary["situation"], Status> = {
  due: { label: "A vencer", icon: Clock, tone: "muted" },
  late: { label: "Em atraso", icon: CircleAlert, tone: "warning" },
  paid: { label: "Pago", icon: CircleCheck, tone: "success" },
  dismissed: { label: "Dispensado", icon: CircleOff, tone: "muted" },
};

export function dueText({ dueOn, total }: Pick<MonthSummary, "dueOn" | "total">) {
  const isWeekend = [0, 6].includes(new Date(dueOn).getUTCDay());
  return `${reais(total)} · vence em ${formatDay(dueOn)}${isWeekend ? `, ${weekday(dueOn)}` : ""}`;
}

export const lateText = (days: number) => `há ${days} ${days === 1 ? "dia" : "dias"}`;

// What is missing in a month, the late rent first. Nothing when all is done.
export function missingTexts(month: MonthSummary) {
  const { advanced, daysLate, feeToReceive, missing, paidInExcess, situation, total, toTransfer, transferOn, way } = month;
  if (situation === "dismissed") return [];
  return [
    situation === "late" && `Há ${lateText(daysLate).slice(3)}. Faltam ${reais(missing)}`,
    situation === "due" && missing < total && `Faltam ${reais(missing)}`,
    way === "account" && toTransfer > 0 && `A repassar: ${reais(toTransfer)}${transferOn ? ` em ${formatDay(transferOn)}` : ""}`,
    way === "direct" && feeToReceive > 0 && `Taxa a receber: ${reais(feeToReceive)}`,
    advanced > 0 && `Você adiantou ${reais(advanced)}`,
    paidInExcess > 0 && `Pago a mais: ${reais(paidInExcess)}`,
  ].filter((text) => text !== false);
}

const amountNames: [keyof MonthAmounts, string][] = [
  ["rent", "o aluguel"],
  ["condominium", "o condomínio"],
  ["propertyTax", "o IPTU"],
  ["fee", "a taxa"],
];
const differing = (one: MonthAmounts, other: MonthAmounts) =>
  amountNames.filter(([name]) => (one[name] ?? 0) !== (other[name] ?? 0));

// The total, or, when it is the same, each amount that is not: "seria R$ 2.500,00, aqui está R$ 2.500,00" says nothing.
export function contractTexts({ amounts, byContract, total }: Pick<MonthDetail, "amounts" | "byContract" | "total">) {
  if (!byContract) return [];
  if (byContract.total === 0) {
    return ["Pelo contrato, este mês não teria aluguel. O que foi pago passa a ser pago a mais."];
  }
  if (byContract.total !== total) {
    return [`Pelo contrato, este mês seria ${reais(byContract.total)}. Aqui está ${reais(total)}.`];
  }
  return differing(amounts, byContract).map(
    ([name, text]) =>
      `Pelo contrato, ${text} deste mês seria ${reais(byContract[name] ?? 0)}. Aqui está ${reais(amounts[name] ?? 0)}.`,
  );
}

export const reasonTexts: Record<DeductionReason | FeeKind, string> = {
  condominium: "Condomínio",
  propertyTax: "IPTU",
  repair: "Conserto",
  brokerage: "Corretagem da locação",
  other: "Outro",
  administration: "Administração",
};

// "Remover este recebimento?"
export function recordNoun(kind: RecordKind, way: MonthSummary["way"]) {
  const nouns: Record<RecordKind, string> = {
    receipt: way === "direct" ? "este pagamento" : "este recebimento",
    transfer: "este repasse",
    deduction: "este desconto",
    return: "esta devolução",
    fee: "esta taxa",
  };
  return nouns[kind];
}

function recordText({ amount, kind, landlord, lateCharges, on, reason }: MonthRecord, way: MonthSummary["way"]) {
  const names: Record<RecordKind, string> = {
    receipt: way === "direct" ? "Pago ao proprietário" : "Recebido",
    transfer: landlord ? `Repassado para ${landlord}` : "Repassado",
    deduction: `Desconto: ${reason ? reasonTexts[reason] : reasonTexts.other}`,
    return: "Devolvido ao inquilino",
    fee: `Taxa recebida${reason ? `: ${reasonTexts[reason]}` : ""}`,
  };
  const charges = `${reais(lateCharges)} de multa e juros`;
  if (lateCharges > 0 && amount === 0) return `${names[kind]} · ${charges} · ${formatDay(on)}`;
  return `${names[kind]} · ${reais(amount)}${lateCharges > 0 ? ` e ${charges}` : ""} · ${formatDay(on)}`;
}

export const isRecord = (change: MonthChange): change is MonthRecord => "amount" in change;

export function monthChangeText(change: MonthChange, way: MonthSummary["way"]) {
  if (isRecord(change)) return recordText(change, way);
  if (change.kind === "dismissed") return "Mês dispensado";
  if (change.kind === "restored") return "O mês voltou a valer";
  const { after, before } = change;
  const changes = differing(before, after).map(
    ([name, text]) => `${text.slice(2)} de ${reais(before[name] ?? 0)} para ${reais(after[name] ?? 0)}`,
  );
  return `Valores alterados: ${changes.join(", ")}`;
}
