import { z } from "zod";
import { isValidDate } from "@/components/shared/business-date";
import { toInstant } from "@/components/shared/dates";
import { formatMoney, invalidMoney, parseMoney } from "@/components/shared/money";
import type { Unit, UnitTerms } from "../api/use-units";
import { optional, required } from "./development";

export const unitSchema = z.object({
  block: optional(50),
  number: required("Informe o número da unidade.", 50),
  floor: optional(50),
  floor_plan_id: z.string().min(1, "Escolha a planta."),
  price: z.string().refine((text) => !text.trim() || Boolean(parseMoney(text)), invalidMoney),
});
export type UnitValues = z.infer<typeof unitSchema>;

export const toUnit = (unit: Unit | undefined, onlyPlanId = ""): UnitValues => ({
  block: unit?.block ?? "",
  number: unit?.number ?? "",
  floor: unit?.floor ?? "",
  floor_plan_id: unit?.floor_plan_id ?? onlyPlanId,
  price: typeof unit?.price_cents === "number" ? formatMoney(unit.price_cents) : "",
});

export const toUnitTerms = ({ block, floor, floor_plan_id, number, price }: UnitValues): UnitTerms => ({
  floor_plan_id,
  number: number.trim(),
  block: block.trim() || null,
  floor: floor.trim() || null,
  price_cents: parseMoney(price) ?? null,
});

export type ReservationValues = { date: string; time: string; accepts: boolean };

const isWhole = ({ date, time }: ReservationValues) => isValidDate(date) && /^([01]\d|2[0-3]):[0-5]\d$/.test(time);

export const reservationSchema = (asksRegistration: boolean) =>
  z.custom<ReservationValues>().superRefine((values, context) => {
    const report = (path: keyof ReservationValues, message: string) =>
      context.addIssue({ code: "custom", path: [path], message });
    if (!isWhole(values)) report("date", "Informe o dia e a hora.");
    else if (Date.parse(toInstant(values.date, values.time)) <= Date.now()) {
      report("date", "Escolha um dia e uma hora que ainda não passaram.");
    }
    if (asksRegistration && !values.accepts) {
      report("accepts", "Confirme que você já conferiu a reserva com a construtora.");
    }
  });
