import type { components } from "@/lib/api/schema";
import type {
  ControlChoices,
  ControlStart,
  DeductionReason,
  MonthAction,
  MonthAmounts,
  MonthChange,
  MonthDetail,
  MonthSummary,
} from "../schemas/month";
import type { NewRecord } from "../schemas/month-forms";

type Schemas = components["schemas"];
export type MonthControl = Schemas["PropertyRentalMonthControlDto"];

export const toSummary = (rentalId: string, month: Schemas["PropertyRentalMonthDto"]): MonthSummary => ({
  rentalId,
  month: month.month,
  situation: month.situation,
  way: month.rent_receiver === "landlord" ? "direct" : "account",
  total: month.total_cents,
  dueOn: month.due_on,
  daysLate: month.days_late,
  missing: month.missing_cents,
  late: month.late_cents,
  toTransfer: month.to_transfer_cents,
  transferOn: month.transfer_on ?? null,
  feeToReceive: month.fee_to_receive_cents,
  advanced: month.advanced_cents,
  paidInExcess: month.excess_cents,
  isToCheck: month.is_to_check,
});

const toAmounts = (amounts: Schemas["PropertyRentalMonthAmountsDto"]): MonthAmounts => ({
  rent: amounts.rent_cents,
  condominium: amounts.condominium_fee_cents,
  propertyTax: amounts.property_tax_cents,
  fee: amounts.fee_cents,
});

export const fromAmounts = ({ condominium, fee, propertyTax, rent }: MonthAmounts) => ({
  rent_cents: rent,
  condominium_fee_cents: condominium,
  property_tax_cents: propertyTax,
  fee_cents: fee,
});

const actions: Record<Schemas["PropertyRentalMonthActionDto"], MonthAction> = {
  receipt: "receipt",
  return: "return",
  deduction: "deduction",
  transfer: "transfer",
  fee: "fee",
  change_amounts: "amounts",
  use_contract_amounts: "useContract",
  dismiss: "dismissal",
  undo_dismissal: "undoDismissal",
  remove_record: "removeRecord",
};

export const toDetail = (rentalId: string, month: Schemas["PropertyRentalMonthDetailDto"]): MonthDetail => ({
  ...toSummary(rentalId, month),
  version: month.version,
  rentalVersion: month.rental_version,
  amounts: toAmounts(month.amounts),
  contractFee: month.contract_fee_cents,
  parts: month.parts.map(({ days, days_of_month, rent_cents }) => ({ days, daysOfMonth: days_of_month, rent: rent_cents })),
  received: month.received_cents,
  lateCharges: month.late_charges_cents,
  returned: month.returned_cents,
  earnedFee: month.earned_fee_cents,
  receivedFee: month.received_fee_cents,
  deducted: month.deducted_cents,
  transferred: month.transferred_cents,
  byContract: month.by_contract && { ...toAmounts(month.by_contract.amounts), total: month.by_contract.total_cents },
  landlords: month.landlords.map(({ contact_id, is_landlord, name, proposed_cents, transferred_cents }) => ({
    id: contact_id,
    name,
    transferred: transferred_cents,
    proposed: proposed_cents ?? undefined,
    isLandlord: is_landlord,
  })),
  haveSharesChanged: month.have_shares_changed,
  lateTenants: (month.late_tenants ?? []).map(({ contact_id, contact_type, name, whatsapp }) => ({
    id: contact_id,
    type: contact_type,
    name,
    phone: whatsapp,
  })),
  brokerage: month.brokerage && { missing: month.brokerage.missing_cents, fits: month.brokerage.fits_cents },
  actions: month.actions.map((action) => actions[action]),
});

const reasons: Record<Schemas["PropertyRentalDeductionReasonDto"], DeductionReason> = {
  condominium_fee: "condominium",
  property_tax: "propertyTax",
  repair: "repair",
  brokerage: "brokerage",
  other: "other",
};
const reasonsOfApi = {
  condominium: "condominium_fee",
  propertyTax: "property_tax",
  repair: "repair",
  brokerage: "brokerage",
  other: "other",
} satisfies Record<DeductionReason, Schemas["PropertyRentalDeductionReasonDto"]>;

export function toChange({ changed_at, changed_by, content, id }: Schemas["PropertyRentalMonthChangeDto"]): MonthChange {
  const signed = { id, author: changed_by?.name ?? null, at: changed_at };
  switch (content.type) {
    case "record":
      return {
        ...signed,
        kind: content.kind,
        on: content.on,
        amount: content.amount_cents,
        lateCharges: content.late_charges_cents,
        landlord: content.landlord_name ?? null,
        reason: content.reason ? reasons[content.reason] : (content.fee_kind ?? null),
        isRemoved: content.is_removed,
      };
    case "amounts_changed":
      return { ...signed, kind: "amounts", before: toAmounts(content.before), after: toAmounts(content.after) };
    case "dismissed":
      return { ...signed, kind: "dismissed" };
    case "dismissal_undone":
      return { ...signed, kind: "restored" };
  }
}

// The API refuses a field that is not of the kind.
export function fromRecord(record: NewRecord): Schemas["PropertyRentalMonthRecordBody"] {
  const { amount: amount_cents, confirmsAdvance: confirms_advance, kind, landlord, lateCharges, on, reason } = record;
  switch (kind) {
    case "receipt":
      return { kind, on, amount_cents, late_charges_cents: lateCharges };
    case "return":
      return { kind, on, amount_cents };
    case "transfer":
      return { kind, on, amount_cents, contact_id: landlord ?? "", confirms_advance };
    case "deduction":
      return { kind, on, amount_cents, reason: reasonsOfApi[reason as DeductionReason], confirms_advance };
    case "fee":
      return { kind, on, amount_cents, fee_kind: reason === "brokerage" ? "brokerage" : "administration" };
  }
}

const payers = { tenant: "tenant", with_rent: "withRent" } as const;
export const payersOfApi = { tenant: "tenant", withRent: "with_rent" } as const;

export const toControlStart = (control: MonthControl): ControlStart => ({
  isOn: control.is_on,
  way: control.rent_receiver === "landlord" ? "direct" : "account",
  startsIn: control.earliest_month,
  endsIn: control.latest_month,
  hasCondominium: control.has_condominium_fee,
  hasPropertyTax: control.has_property_tax,
  isChargeFixed: control.is_charged_month_fixed,
  monthsToChangeFrom: control.months_to_change_from,
  firstMonth: control.first_month,
  charges: control.charged_month,
  condominium: control.condominium_fee && payers[control.condominium_fee],
  propertyTax: control.property_tax && payers[control.property_tax],
  payersFrom: null,
});

export const toMove = (move: Schemas["PropertyRentalMonthMoveDto"]) => ({
  month: move.month,
  oldTotal: move.old_total_cents,
  newTotal: move.new_total_cents,
  oldFee: move.old_fee_cents,
  newFee: move.new_fee_cents,
});

export const fromChoices = ({ charges, condominium, firstMonth, payersFrom, propertyTax }: ControlChoices) => ({
  first_month: firstMonth,
  // The form requires it.
  charged_month: charges ?? "previous",
  condominium_fee: condominium && payersOfApi[condominium],
  property_tax: propertyTax && payersOfApi[propertyTax],
  payers_from: payersFrom,
});

// From the names of the API to the ones of the forms.
export const recordFields = {
  on: "day",
  amount_cents: "amount",
  late_charges_cents: "lateCharges",
  contact_id: "landlord",
  fee_kind: "feeKind",
  confirms_advance: "confirmsAdvance",
};
export const amountFields = {
  rent_cents: "rent",
  condominium_fee_cents: "condominium",
  property_tax_cents: "propertyTax",
  fee_cents: "fee",
  confirms_excess: "confirmsLower",
};
export const controlFields = {
  first_month: "month",
  charged_month: "charges",
  condominium_fee: "condominium",
  property_tax: "propertyTax",
  payers_from: "payersFrom",
};
