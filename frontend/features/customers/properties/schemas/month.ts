// What the screens of the month show, in their own names. `api/month-answers.ts` reads the answers of the API into these.
// Amounts are in cents.

// "account": the money goes through the account of the broker. "direct": the tenant pays the owner.
export type MoneyWay = "account" | "direct";

export type MonthAmounts = {
  rent: number;
  // Null when it is not part of the month.
  condominium: number | null;
  propertyTax: number | null;
  fee: number;
};

export type MonthSummary = {
  // Two rentals of one property may have the same month.
  rentalId: string;
  // "2027-01"
  month: string;
  situation: "due" | "late" | "paid" | "dismissed";
  way: MoneyWay;
  total: number;
  dueOn: string;
  daysLate: number;
  // The most that a receipt takes. What to ask for is `late`.
  missing: number;
  // Of a month to check, only what is missing by the contract. In the direct way, only the fee.
  late: number;
  toTransfer: number;
  transferOn: string | null;
  feeToReceive: number;
  advanced: number;
  paidInExcess: number;
  // The rental ended and its contract asks less than the amounts here, until somebody chooses.
  isToCheck: boolean;
};

export type MonthAction =
  | "receipt"
  | "transfer"
  | "deduction"
  | "return"
  | "fee"
  | "amounts"
  | "dismissal"
  | "undoDismissal"
  | "useContract"
  | "removeRecord";

export type MonthDetail = MonthSummary & {
  // What the API compares with the ones of the moment before it saves.
  version: number;
  rentalVersion: number;
  amounts: MonthAmounts;
  // Only in a month that is not whole, or that has an adjustment.
  // What the contract gives over the amounts that the month has now.
  contractFee: number;
  parts: { days: number; daysOfMonth: number; rent: number }[];
  received: number;
  lateCharges: number;
  returned: number;
  earnedFee: number;
  receivedFee: number;
  deducted: number;
  transferred: number;
  // Only when the contract changed after something was recorded.
  byContract: (MonthAmounts & { total: number }) | null;
  // One who left the rental stays while there is something passed on to them.
  // `proposed`: only when the rental has the percentage of each one.
  landlords: { id: string; name: string; transferred: number; proposed?: number; isLandlord: boolean }[];
  // The percentages changed after a transfer of the month: nothing is proposed for each one.
  haveSharesChanged?: boolean;
  // Who to write to about a late rent that goes through the broker, and nobody otherwise.
  lateTenants: { id: string; type: "person" | "company"; name: string; phone: string }[];
  // Of the whole rental, and what fits in this month.
  brokerage: { missing: number; fits: number } | null;
  // What the API lets this person do now.
  actions: MonthAction[];
};

export type RecordKind = "receipt" | "transfer" | "deduction" | "return" | "fee";
export type DeductionReason = "condominium" | "propertyTax" | "repair" | "brokerage" | "other";
export type FeeKind = "administration" | "brokerage";

type Signed = { id: string; author: string | null; at: string };
export type MonthRecord = Signed & {
  kind: RecordKind;
  on: string;
  amount: number;
  lateCharges: number;
  // Null also when it was removed, or the person was anonymized.
  landlord: string | null;
  reason: DeductionReason | FeeKind | null;
  isRemoved: boolean;
};
export type MonthChange =
  | MonthRecord
  | (Signed & { kind: "amounts"; before: MonthAmounts; after: MonthAmounts })
  | (Signed & { kind: "dismissed" | "restored" });

export type ControlChoices = {
  firstMonth: string;
  charges: "previous" | "current" | null;
  // Null when the contract has no such amount, or while nobody chose.
  condominium: "tenant" | "withRent" | null;
  propertyTax: "tenant" | "withRent" | null;
  // From which another answer to who pays counts. Null while none changes.
  payersFrom: string | null;
};
export type ControlStart = ControlChoices & {
  isOn: boolean;
  way: MoneyWay;
  // The first and the last month that may be chosen.
  startsIn: string;
  endsIn: string;
  hasCondominium: boolean;
  hasPropertyTax: boolean;
  // While any record is there, the month that the due date charges is only text.
  isChargeFixed: boolean;
  monthsToChangeFrom: string[];
};

export type MonthRental = { propertyId: string; title: string; code: string; month: MonthSummary };
export type RentalFilter = "all" | "late" | "toTransfer" | "feeToReceive" | "toCheck";
export type MonthSums = {
  toReceive: number;
  late: number;
  // Null when no rental goes through the account.
  ofOwners: number | null;
  // Null when no tenant pays the owner. A part of it may be of a late month: never added to `late`.
  feeToReceive: number | null;
  advanced: number;
  paidInExcess: number;
};
