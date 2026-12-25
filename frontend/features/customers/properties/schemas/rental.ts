import { z } from "zod";
import { businessDate, invalidDate, isValidDate } from "@/components/shared/business-date";
import { formatMoney, invalidMoney, parseMoney } from "@/components/shared/money";
import { formatPercentage, parsePercentage, savedPercentage } from "@/features/customers/shared/schemas/fee";
import { text } from "@/features/customers/shared/schemas/text";
import type { Rental, RentalProperty, RentalTerms } from "../api/use-rentals";
import type { Customer } from "./property";
import { personId } from "../components/person-name";

type Management = NonNullable<RentalTerms["management"]>;

export const maxPeople = 10;
const wholeFee = 1_000_000;
// parsePercentage has four decimal places, and the fee of a rental takes two.
const feeStep = 100;

// Who is being registered in a list. What was typed stays while the person searches or closes the group.
export type PersonDraft = { isOpen: boolean; name: string; whatsapp: string; ownership: "me" | "agency" | "" };
export const noDraft: PersonDraft = { isOpen: false, name: "", whatsapp: "", ownership: "" };

export type RentalValues = {
  kind: RentalTerms["kind"] | "";
  starts_on: string;
  term: "date" | "no_end" | "";
  ends_on: string;
  landlord_ids: string[];
  tenant_ids: Customer[];
  guarantor_ids: Customer[];
  new_tenant: PersonDraft;
  new_guarantor: PersonDraft;
  rent_cents: string;
  due_day: string;
  condominium_fee_cents: string;
  property_tax_cents: string;
  guarantee: NonNullable<RentalTerms["guarantee"]> | "";
  guarantee_ends_on: string;
  adjustment_index: string;
  next_adjustment_on: string;
  // Empty until the person answers: the control of the months depends on it.
  manages: "yes" | "no" | "";
  rent_receiver: Management["rent_receiver"] | "";
  fee_kind: "not_informed" | "percentage" | "amount";
  fee: string;
  fee_base: NonNullable<Management["fee_base"]> | "";
  transfer_day: string;
  brokerage_cents: string;
  // Only of one that ended.
  ended_on: string;
  confirms_new_ended_on: boolean;
};

const isDay = (typed: string) => /^\d{1,2}$/.test(typed.trim()) && Number(typed) >= 1 && Number(typed) <= 31;
const invalidDay = "Informe um dia de 1 a 31.";
const unfinished = "Termine de cadastrar esta pessoa ou volte para a busca.";

export const hasTerm = ({ kind, term }: Pick<RentalValues, "kind" | "term">) => kind === "vacation" || term === "date";
export const hasGuarantee = (guarantee: RentalValues["guarantee"]) => guarantee !== "" && guarantee !== "none";

// What a choice hides is neither checked nor sent.
// `saved`: the one being corrected.
export const rentalSchema = (saved?: Rental) =>
  z.custom<RentalValues>().superRefine((values, context) => {
    const refuse = (field: keyof RentalValues, message: string) =>
      context.addIssue({ code: "custom", path: [field], message });
    const checkMoney = (field: "condominium_fee_cents" | "property_tax_cents" | "brokerage_cents") => {
      if (values[field].trim() && parseMoney(values[field]) === undefined) refuse(field, invalidMoney);
    };
    const { ends_on, fee, fee_base, fee_kind, guarantee, landlord_ids, rent_cents, starts_on, tenant_ids } = values;

    if (!values.kind) refuse("kind", "Escolha o tipo de locação.");
    if (!starts_on) refuse("starts_on", "Informe o início.");
    else if (!isValidDate(starts_on)) refuse("starts_on", invalidDate);
    if (hasTerm(values)) {
      if (!ends_on) refuse("ends_on", "Informe o fim.");
      else if (!isValidDate(ends_on)) refuse("ends_on", invalidDate);
      else if (isValidDate(starts_on) && ends_on < starts_on) refuse("ends_on", "O fim não pode ser antes do início.");
    } else if (!values.term) refuse("term", "Escolha se tem prazo.");

    if (landlord_ids.length === 0) refuse("landlord_ids", "Escolha o locador.");
    if (values.new_tenant.isOpen) refuse("tenant_ids", unfinished);
    else if (tenant_ids.length === 0) refuse("tenant_ids", "Inclua pelo menos um inquilino.");
    else if (tenant_ids.some(({ id }) => landlord_ids.includes(id)))
      refuse("tenant_ids", "O locador não pode ser também o inquilino.");

    if (!rent_cents.trim()) refuse("rent_cents", "Informe o aluguel.");
    else if (!parseMoney(rent_cents)) refuse("rent_cents", invalidMoney);
    if (!values.due_day.trim()) refuse("due_day", "Informe o dia do vencimento.");
    else if (!isDay(values.due_day)) refuse("due_day", invalidDay);
    checkMoney("condominium_fee_cents");
    checkMoney("property_tax_cents");

    if (hasGuarantee(guarantee) && values.guarantee_ends_on && !isValidDate(values.guarantee_ends_on))
      refuse("guarantee_ends_on", invalidDate);
    if (guarantee === "guarantor") {
      if (values.new_guarantor.isOpen) refuse("guarantor_ids", unfinished);
      else if (values.guarantor_ids.length === 0) refuse("guarantor_ids", "Inclua pelo menos um fiador.");
    }

    if (values.kind !== "vacation") {
      const { error } = text(60).safeParse(values.adjustment_index);
      if (error) refuse("adjustment_index", error.issues[0].message);
      if (values.next_adjustment_on && !isValidDate(values.next_adjustment_on)) refuse("next_adjustment_on", invalidDate);
    }

    if (!values.manages) refuse("manages", "Escolha se você administra este aluguel.");
    if (values.manages === "yes") {
      if (!values.rent_receiver) refuse("rent_receiver", "Escolha quem recebe o aluguel.");
      if (fee_kind === "amount" && parseMoney(fee) === undefined) refuse("fee", invalidMoney);
      if (fee_kind === "percentage") {
        const share = parsePercentage(fee);
        if (share === undefined || share % feeStep) refuse("fee", "Use até 2 casas decimais, como 8,5.");
        else if (share > wholeFee) refuse("fee", "A porcentagem vai de 0 a 100.");
        if (!fee_base) refuse("fee_base", "Escolha sobre o que a taxa é calculada.");
        else if (fee_base === "rent_and_charges" && !parseMoney(values.condominium_fee_cents) && !parseMoney(values.property_tax_cents))
          refuse("fee_base", "Informe o condomínio ou o IPTU desta locação, ou escolha Só o aluguel.");
      }
      if (values.rent_receiver === "broker" && values.transfer_day.trim() && !isDay(values.transfer_day))
        refuse("transfer_day", invalidDay);
    }
    checkMoney("brokerage_cents");

    if (saved?.ending) {
      const { ended_on } = values;
      if (!isValidDate(ended_on)) refuse("ended_on", invalidDate);
      else if (ended_on > businessDate()) refuse("ended_on", "A data do encerramento não pode ser depois de hoje.");
      else if (ended_on < starts_on) refuse("ended_on", "O encerramento não pode ser antes do início.");
      else if (ended_on !== saved.ending.ended_on && !values.confirms_new_ended_on)
        refuse("confirms_new_ended_on", "Confirme a nova data.");
    }
  });

const money = (cents: number | null | undefined) => (typeof cents === "number" ? formatMoney(cents) : "");

// The charges of a rental are monthly, and the property may have a yearly tax.
export function newRental(property: RentalProperty, owners: string[]): RentalValues {
  const { condominium_fee_cents, property_tax_cents: tax, property_tax_period, rent_cents } = property;
  const isYearly = property_tax_period === "yearly";
  return {
    kind: "",
    starts_on: "",
    term: "",
    ends_on: "",
    landlord_ids: owners.length === 1 ? owners : [],
    tenant_ids: [],
    guarantor_ids: [],
    new_tenant: noDraft,
    new_guarantor: noDraft,
    rent_cents: money(rent_cents),
    due_day: "",
    condominium_fee_cents: money(condominium_fee_cents),
    property_tax_cents: money(isYearly && typeof tax === "number" ? Math.round(tax / 12) : tax),
    guarantee: "",
    guarantee_ends_on: "",
    adjustment_index: "",
    next_adjustment_on: "",
    manages: "",
    rent_receiver: "",
    fee_kind: "not_informed",
    fee: "",
    fee_base: "",
    transfer_day: "",
    brokerage_cents: "",
    ended_on: "",
    confirms_new_ended_on: false,
  };
}

const customers = (people: Rental["tenants"]): Customer[] =>
  people.map((person) => ({
    id: personId(person),
    name: person.is_removed ? `${person.name} (cliente removido)` : person.name,
    isUnseen: !person.contact_id,
  }));

export function savedRental(rental: Rental): RentalValues {
  const { fee_base, fee_cents, fee_percentage, rent_receiver, transfer_day } = rental.management?.terms ?? {};
  const hasAmount = typeof fee_cents === "number";
  return {
    kind: rental.kind,
    starts_on: rental.starts_on,
    term: rental.ends_on ? "date" : "no_end",
    ends_on: rental.ends_on ?? "",
    landlord_ids: rental.landlords.map(personId),
    tenant_ids: customers(rental.tenants),
    guarantor_ids: customers(rental.guarantors),
    new_tenant: noDraft,
    new_guarantor: noDraft,
    rent_cents: formatMoney(rental.rent_cents),
    due_day: String(rental.due_day),
    condominium_fee_cents: money(rental.condominium_fee_cents),
    property_tax_cents: money(rental.property_tax_cents),
    guarantee: rental.guarantee ?? "",
    guarantee_ends_on: rental.guarantee_ends_on ?? "",
    adjustment_index: rental.adjustment_index ?? "",
    next_adjustment_on: rental.next_adjustment_on ?? "",
    manages: rental.management ? "yes" : "no",
    rent_receiver: rent_receiver ?? "",
    fee_kind: hasAmount ? "amount" : fee_percentage ? "percentage" : "not_informed",
    fee: hasAmount ? formatMoney(fee_cents) : savedPercentage(fee_percentage),
    fee_base: fee_base ?? "",
    transfer_day: transfer_day ? String(transfer_day) : "",
    brokerage_cents: money(rental.brokerage_cents),
    ended_on: rental.ending?.ended_on ?? "",
    confirms_new_ended_on: false,
  };
}

const ids = (people: Customer[]) => people.map(({ id }) => id);

function toManagement(values: RentalValues): Management | null {
  const { fee, fee_kind, manages, rent_receiver, transfer_day } = values;
  if (manages !== "yes" || !rent_receiver) return null;
  const share = parsePercentage(fee);
  const hasPercentage = fee_kind === "percentage" && share !== undefined;
  return {
    rent_receiver,
    fee_cents: fee_kind === "amount" ? parseMoney(fee) : null,
    fee_percentage: hasPercentage ? formatPercentage(share).replace(",", ".") : null,
    fee_base: (hasPercentage && values.fee_base) || null,
    transfer_day: rent_receiver === "broker" && transfer_day.trim() ? Number(transfer_day) : null,
  };
}

export function toRentalTerms(values: RentalValues): RentalTerms {
  const { guarantee, kind } = values;
  const isVacation = kind === "vacation";
  return {
    kind: kind as RentalTerms["kind"],
    landlord_ids: values.landlord_ids,
    tenant_ids: ids(values.tenant_ids),
    guarantor_ids: guarantee === "guarantor" ? ids(values.guarantor_ids) : [],
    starts_on: values.starts_on,
    ends_on: hasTerm(values) ? values.ends_on : null,
    has_no_end: !hasTerm(values),
    rent_cents: parseMoney(values.rent_cents) ?? 0,
    condominium_fee_cents: parseMoney(values.condominium_fee_cents) ?? null,
    property_tax_cents: parseMoney(values.property_tax_cents) ?? null,
    due_day: Number(values.due_day),
    guarantee: guarantee || null,
    guarantee_ends_on: (hasGuarantee(guarantee) && values.guarantee_ends_on) || null,
    adjustment_index: (!isVacation && values.adjustment_index.trim()) || null,
    next_adjustment_on: (!isVacation && values.next_adjustment_on) || null,
    management: toManagement(values),
    brokerage_cents: parseMoney(values.brokerage_cents) ?? null,
  };
}
