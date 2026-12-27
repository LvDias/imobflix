import { z } from "zod";
import { formatMoney, invalidMoney, parseMoney } from "@/components/shared/money";
import type { FloorPlan } from "../api/use-developments";

export type SimulationValues = { down: string; count: string; installment: string };
export type Simulation = { down: number; count: number; each: number; last: number; installments: number; balance: number };

const amount = (cents: number | null | undefined) => (cents ? formatMoney(cents) : "");

export const toSimulation = (price: NonNullable<FloorPlan["price"]>): SimulationValues => ({
  down: amount(price.down_payment_cents),
  count: "",
  installment: amount(price.installment_cents),
});

/** Down payment, installments and balance add up to the price. Undefined when they do not fit in it. */
export function simulate(price: number, down: number, count: number, installment: number | undefined): Simulation | undefined {
  const rest = price - down;
  const each = installment ?? Math.floor(rest / count);
  const installments = installment === undefined ? rest : installment * count;
  if (each <= 0 || installments > rest) return undefined;
  return { down, count, each, last: installments - each * (count - 1), installments, balance: rest - installments };
}

export const simulationSchema = (price: number) =>
  z.custom<SimulationValues>().transform((values, context): Simulation => {
    const refuse = (field: keyof SimulationValues, message: string) => {
      context.addIssue({ code: "custom", path: [field], message });
      return z.NEVER;
    };
    const down = values.down.trim() ? parseMoney(values.down) : 0;
    const count = /^\d{1,3}$/.test(values.count.trim()) ? Number(values.count) : 0;
    const installment = values.installment.trim() ? parseMoney(values.installment) : undefined;
    if (down === undefined) return refuse("down", invalidMoney);
    if (down > price) return refuse("down", "A entrada não pode passar do preço.");
    if (count < 1 || count > 600) return refuse("count", "Informe de 1 a 600 parcelas.");
    if (values.installment.trim() && installment === undefined) return refuse("installment", invalidMoney);
    if (installment === 0) return refuse("installment", "Informe um valor maior que zero ou deixe vazio.");
    return (
      simulate(price, down, count, installment) ??
      refuse("count", "As parcelas não cabem no que falta pagar. Mude a entrada, a quantidade ou o valor.")
    );
  });

export const installmentsText = ({ count, each, last }: Simulation) => {
  if (count === 1) return `1 de R$ ${formatMoney(last)}`;
  if (each === last) return `${count} de R$ ${formatMoney(each)}`;
  return `${count - 1} de R$ ${formatMoney(each)} e a última de R$ ${formatMoney(last)}`;
};
