import { CircleAlert, CircleCheck, CircleOff, Clock } from "lucide-react";
import { businessDate } from "@/components/shared/business-date";
import { guaranteeLabels } from "@/components/shared/property-text";
import { formatMoney } from "@/components/shared/money";
import type { Status } from "@/components/shared/status-badge";
import { formatDay } from "@/features/customers/shared/components/dates";
import { savedPercentage } from "@/features/customers/shared/schemas/fee";
import type { Rental, RentalChange, RentalManagement, RentalSituation, RentalTerms } from "../api/use-rentals";

export const kindTexts: Record<Rental["kind"], string> = {
  residential: "Residencial",
  commercial: "Comercial",
  vacation: "Temporada",
};

export const guaranteeTexts: Record<NonNullable<Rental["guarantee"]>, string> = { none: "Sem garantia", ...guaranteeLabels };

export const receiverTexts: Record<NonNullable<RentalTerms["management"]>["rent_receiver"], string> = {
  broker: "Passa pela minha conta",
  landlord: "O inquilino paga direto ao proprietário",
};

export const states: Record<Rental["state"], Status> = {
  starts_later: { label: "Ainda não começou", icon: Clock, tone: "muted" },
  in_force: { label: "Em vigor", icon: CircleCheck, tone: "success" },
  end_passed: { label: "Prazo terminou", icon: CircleAlert, tone: "warning" },
  ended: { label: "Encerrada", icon: CircleOff, tone: "muted" },
};

export const monthly = (cents: number) => `R$ ${formatMoney(cents)} por mês`;

// The rent of today and, when the last adjustment only starts later, that one too.
export function rentText({ last_adjustment, rent_cents }: Rental) {
  const next = last_adjustment && last_adjustment.starts_on > businessDate() ? last_adjustment : undefined;
  const later = next ? ` e ${monthly(next.new_rent_cents)} a partir de ${formatDay(next.starts_on)}` : "";
  return `${monthly(rent_cents)}${later}`;
}

export function situationText({ is_rented, starts_on, ends_on }: RentalSituation, today: string) {
  if (!is_rented || !starts_on) return "Nenhuma locação em vigor.";
  if (ends_on && ends_on < today) return `Alugado. O prazo terminou em ${formatDay(ends_on)}.`;
  if (starts_on > today) {
    return `Alugado a partir de ${formatDay(starts_on)}, ${ends_on ? `até ${formatDay(ends_on)}` : "sem prazo"}`;
  }
  return ends_on ? `Alugado até ${formatDay(ends_on)}` : "Alugado, sem prazo";
}

export function feeText({ terms, monthly_fee_cents }: RentalManagement) {
  const { fee_base, fee_cents, fee_percentage } = terms;
  if (typeof fee_cents === "number") return monthly(fee_cents);
  if (!fee_percentage) return undefined;
  const base = fee_base === "rent_and_charges" ? "do aluguel, condomínio e IPTU" : "do aluguel";
  const amount = typeof monthly_fee_cents === "number" ? ` (${monthly(monthly_fee_cents)})` : "";
  return `${savedPercentage(fee_percentage)}% ${base}${amount}`;
}

const fieldTexts: Record<RentalChange["fields"][number], string> = {
  kind: "tipo de locação",
  landlords: "locador",
  landlord_shares: "porcentagem de cada locador",
  tenants: "inquilinos",
  guarantors: "fiadores",
  start: "início",
  end: "fim",
  rent: "aluguel",
  condominium_fee: "condomínio",
  property_tax: "IPTU",
  due_day: "dia do vencimento",
  guarantee: "garantia",
  guarantee_end: "fim da garantia",
  adjustment_index: "índice",
  next_adjustment: "próximo reajuste",
  management: "administração",
  brokerage: "comissão da locação",
  ended_on: "data do encerramento",
};

// A percentage of the API, which may be negative.
export const signedPercentage = (percentage: string) =>
  `${percentage.startsWith("-") ? "-" : ""}${savedPercentage(percentage.replace("-", ""))}%`;

export function changeText({ kind, fields, adjustment, ends_on, ended_on, penalty_cents }: RentalChange) {
  const rents = adjustment && [
    `R$ ${formatMoney(adjustment.old_rent_cents)}`,
    `R$ ${formatMoney(adjustment.new_rent_cents)}`,
  ];
  const texts: Record<RentalChange["kind"], string> = {
    registered: "Locação registrada",
    corrected: `Corrigido: ${fields.map((field) => fieldTexts[field]).join(", ")}`,
    adjusted: `Aluguel reajustado${rents ? `: de ${rents[0]} para ${rents[1]}` : ""}`,
    adjustment_undone: `Reajuste desfeito${rents ? `: de ${rents[1]} para ${rents[0]}` : ""}`,
    renewed: `Renovada${ends_on ? ` até ${formatDay(ends_on)}` : ""}`,
    went_on_without_end: "Segue sem prazo",
    ended: `Encerrada${ended_on ? ` em ${formatDay(ended_on)}` : ""}`,
    ending_undone: "Encerramento desfeito",
  };
  const details = [
    adjustment?.percentage && signedPercentage(adjustment.percentage),
    kind === "adjusted" && adjustment && `a partir de ${formatDay(adjustment.starts_on)}`,
    typeof penalty_cents === "number" && `multa proporcional calculada: R$ ${formatMoney(penalty_cents)}`,
  ].filter(Boolean);
  return [texts[kind], ...details].join(" · ");
}
