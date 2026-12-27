import { CircleAlert, CircleCheck, CircleOff, Clock, TriangleAlert } from "lucide-react";
import { businessDate } from "@/components/shared/business-date";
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
  MonthRental,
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

export const currentMonth = (today: string) => today.slice(0, 7);

export type MonthMove = { month: string; oldTotal: number; newTotal: number; oldFee: number; newFee: number };

// Months in a row with the same change are said together.
export function moveTexts(moves: MonthMove[]) {
  const groups: MonthMove[][] = [];
  const amounts = ({ newFee, newTotal, oldFee, oldTotal }: MonthMove) => [oldTotal, newTotal, oldFee, newFee].join();
  for (const move of moves) {
    const group = groups.at(-1);
    const last = group?.at(-1);
    if (group && last && moveMonth(last.month, 1) === move.month && amounts(last) === amounts(move)) group.push(move);
    else groups.push([move]);
  }
  return groups.map((group) => {
    const [first] = group;
    const { newFee, newTotal, oldFee, oldTotal } = first;
    const last = group[group.length - 1];
    return {
      months:
        group.length === 1
          ? monthTitle(first.month)
          : `De ${monthText(first.month)} a ${monthText(last.month)} (${group.length} meses)`,
      changes: [
        oldTotal !== newTotal && `Valor do mês: de ${reais(oldTotal)} para ${reais(newTotal)}`,
        oldFee !== newFee && `Sua taxa: de ${reais(oldFee)} para ${reais(newFee)}`,
      ].filter((change) => change !== false),
    };
  });
}

export const payerQuestions = { condominium: "Quem paga o condomínio?", propertyTax: "Quem paga o IPTU?" };
export const payerOptions = (receiver: "broker" | "landlord") => [
  { value: "tenant", label: "O inquilino paga direto", description: "Fica fora do valor do mês." },
  {
    value: "withRent",
    label: "Vem com o aluguel",
    description: `Soma ao que o inquilino paga ${receiver === "broker" ? "para você" : "ao proprietário"}.`,
  },
];

const situations: Record<MonthSummary["situation"], Status> = {
  due: { label: "A vencer", icon: Clock, tone: "muted" },
  late: { label: "Em atraso", icon: CircleAlert, tone: "warning" },
  paid: { label: "Pago", icon: CircleCheck, tone: "success" },
  dismissed: { label: "Dispensado", icon: CircleOff, tone: "muted" },
};

// Before the situation: "Pago" or "A vencer" would hide that somebody has to choose the amount.
export const statusOf = ({ isToCheck, situation }: Pick<MonthSummary, "isToCheck" | "situation">): Status =>
  isToCheck ? { label: "A conferir", icon: TriangleAlert, tone: "warning" } : situations[situation];

export function dueText({ dueOn, isToCheck, situation, total }: Pick<MonthSummary, "dueOn" | "isToCheck" | "situation" | "total">) {
  const isWeekend = [0, 6].includes(new Date(dueOn).getUTCDay());
  // One to check is not late once the contract is covered, also after its day.
  const isOver = situation === "late" || (isToCheck && dueOn < businessDate());
  return `${reais(total)} · ${isOver ? "venceu" : "vence"} em ${formatDay(dueOn)}${isWeekend ? `, ${weekday(dueOn)}` : ""}`;
}

export const lateText = (days: number) => `há ${days} ${days === 1 ? "dia" : "dias"}`;

// What may be asked of the tenant. Nothing in a month to check when the only amount is the one kept there, more than the
// contract asks.
export function owed({ isToCheck, late, missing, situation, way }: MonthSummary) {
  if (!isToCheck) return missing;
  return situation === "late" && way === "account" ? late : 0;
}

// What is missing in a month, the late rent first. Nothing when all is done.
export function missingTexts(month: MonthSummary) {
  const { advanced, daysLate, feeToReceive, isToCheck, missing, paidInExcess, situation, total, toTransfer, transferOn, way } = month;
  if (situation === "dismissed") return [];
  return [
    // The badge of one to check does not say these two.
    isToCheck && situation === "paid" && "Pago",
    // In the direct way, what is late is the fee, which has its own text.
    situation === "late" && way === "direct" && `Em atraso ${lateText(daysLate)}`,
    situation === "late" &&
      way === "account" &&
      `${isToCheck ? "Em atraso há" : "Há"} ${lateText(daysLate).slice(3)}. Faltam ${reais(owed(month))}`,
    situation === "due" && !isToCheck && missing < total && `Faltam ${reais(missing)}`,
    way === "account" && toTransfer > 0 && `A repassar: ${reais(toTransfer)}${transferOn ? ` em ${formatDay(transferOn)}` : ""}`,
    way === "direct" && feeToReceive > 0 && `Taxa a receber: ${reais(feeToReceive)}`,
    advanced > 0 && `Você adiantou ${reais(advanced)}`,
    paidInExcess > 0 && `Pago a mais: ${reais(paidInExcess)}`,
    isToCheck && "A locação acabou e, pelo contrato, este mês vale menos.",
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
  brokerage: "Comissão da locação",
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

// What the fee and the transfer do when the month changes. In the second way there is no transfer.
export const calculatedAgain = (way: MonthSummary["way"]) =>
  way === "direct" ? "A taxa é calculada de novo." : "A taxa e o repasse são calculados de novo.";

export function recordAmount({ amount, lateCharges }: Pick<MonthRecord, "amount" | "lateCharges">) {
  const charges = `${reais(lateCharges)} de multa e juros`;
  if (lateCharges === 0) return reais(amount);
  return amount === 0 ? charges : `${reais(amount)} e ${charges}`;
}

function recordText(record: MonthRecord, way: MonthSummary["way"]) {
  const { kind, landlord, on, reason } = record;
  const names: Record<RecordKind, string> = {
    receipt: way === "direct" ? "Pago ao proprietário" : "Recebido",
    transfer: landlord ? `Repassado para ${landlord}` : "Repassado",
    deduction: `Desconto: ${reason ? reasonTexts[reason] : reasonTexts.other}`,
    return: "Devolvido ao inquilino",
    fee: `Taxa recebida${reason ? `: ${reasonTexts[reason]}` : ""}`,
  };
  return `${names[kind]} · ${recordAmount(record)} · ${formatDay(on)}`;
}

export const isRecord = (change: MonthChange): change is MonthRecord => "amount" in change;

export function monthChangeText(change: MonthChange, way: MonthSummary["way"]) {
  if (isRecord(change)) return recordText(change, way);
  if (change.kind !== "amounts") return change.kind === "dismissed" ? "Mês dispensado" : "O mês voltou a valer";
  const { after, before } = change;
  const changes = differing(before, after).map(
    ([name, text]) => `${text.slice(2)} de ${reais(before[name] ?? 0)} para ${reais(after[name] ?? 0)}`,
  );
  return `Valores alterados: ${changes.join(", ")}`;
}

export const monthPath = ({ month: { month, rentalId }, propertyId }: MonthRental) =>
  `/imoveis/${propertyId}?locacao=${rentalId}&mes=${month}`;
