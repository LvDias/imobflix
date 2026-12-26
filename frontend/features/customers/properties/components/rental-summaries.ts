import { formatDay } from "@/components/shared/business-date";
import { hasGuarantee, hasTerm, type RentalValues } from "../schemas/rental";
import { guaranteeTexts, kindTexts, receiverTexts } from "./rental-texts";

const join = (...parts: (string | false | undefined)[]) => parts.filter(Boolean).join(" · ") || "Não informado";

// What a closed group of the correction has, as it is now in the form.
export const rentalSummaries = {
  contract: (values: RentalValues) =>
    join(
      values.kind && kindTexts[values.kind],
      values.starts_on && `início em ${formatDay(values.starts_on)}`,
      hasTerm(values) ? values.ends_on && `fim em ${formatDay(values.ends_on)}` : "sem prazo",
    ),
  // `fixedRent`: the one that is not changed here.
  values: ({ due_day, rent_cents }: RentalValues, fixedRent?: string) =>
    join(fixedRent ?? (rent_cents && `R$ ${rent_cents} por mês`), due_day && `vence no dia ${due_day}`),
  charges: ({ condominium_fee_cents: fee, property_tax_cents: tax }: RentalValues) =>
    join(fee && `Condomínio: R$ ${fee} por mês`, tax && `IPTU: R$ ${tax} por mês`),
  management: ({ fee, fee_kind, manages, rent_receiver, transfer_day }: RentalValues) =>
    manages === "yes"
      ? join(
          "Você administra",
          rent_receiver && receiverTexts[rent_receiver],
          fee && fee_kind !== "not_informed" && `taxa de ${fee_kind === "amount" ? `R$ ${fee}` : `${fee}%`}`,
          rent_receiver === "broker" && transfer_day && `repasse no dia ${transfer_day}`,
        )
      : join(manages === "no" && "Você não administra"),
  brokerage: ({ brokerage_cents }: RentalValues) => join(brokerage_cents && `R$ ${brokerage_cents}`),
  guarantee: ({ guarantee, guarantee_ends_on, guarantor_ids }: RentalValues) =>
    join(
      guarantee && guaranteeTexts[guarantee],
      guarantee === "guarantor" && guarantor_ids.map(({ name }) => name).join(", "),
      hasGuarantee(guarantee) && guarantee_ends_on && `até ${formatDay(guarantee_ends_on)}`,
    ),
  adjustment: ({ adjustment_index, next_adjustment_on }: RentalValues) =>
    join(adjustment_index, next_adjustment_on && `próximo em ${formatDay(next_adjustment_on)}`),
  ending: ({ ended_on }: RentalValues) => join(ended_on && formatDay(ended_on)),
};
