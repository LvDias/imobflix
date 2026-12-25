import type { MonthDetail, MonthRecord } from "../schemas/month";

// January of 2027 of a rental of R$ 2.500,00, with a fee of 10%, still to be paid.
export const january = (changes: Partial<MonthDetail> = {}): MonthDetail => ({
  rentalId: "locacao",
  month: "2027-01",
  version: 0,
  rentalVersion: 3,
  situation: "due",
  way: "account",
  total: 250_000,
  dueOn: "2027-02-10",
  daysLate: 0,
  missing: 250_000,
  toTransfer: 0,
  transferOn: null,
  feeToReceive: 0,
  advanced: 0,
  paidInExcess: 0,
  isToCheck: false,
  amounts: { rent: 250_000, condominium: null, propertyTax: null, fee: 25_000 },
  contractFee: 25_000,
  parts: [],
  received: 0,
  lateCharges: 0,
  returned: 0,
  earnedFee: 0,
  receivedFee: 0,
  deducted: 0,
  transferred: 0,
  byContract: null,
  landlords: [{ id: "bia", name: "Bia Inventada", transferred: 0, isLandlord: true }],
  lateTenants: [],
  brokerage: null,
  actions: ["receipt", "transfer", "deduction", "amounts", "dismissal", "useContract", "removeRecord"],
  // As the API, for a month that is not to check.
  late: changes.situation === "late" ? (changes.missing ?? 250_000) : 0,
  ...changes,
});

// Paid whole, with the transfer still to be done.
export const paid = (changes: Partial<MonthDetail> = {}) =>
  january({
    situation: "paid",
    missing: 0,
    received: 250_000,
    earnedFee: 25_000,
    toTransfer: 225_000,
    transferOn: "2027-02-15",
    actions: ["receipt", "transfer", "deduction", "amounts", "useContract", "removeRecord"],
    ...changes,
  });

export const receipt = (changes: Partial<MonthRecord> = {}): MonthRecord => ({
  id: "recebimento",
  kind: "receipt",
  on: "2027-02-10",
  amount: 150_000,
  lateCharges: 0,
  landlord: null,
  reason: null,
  isRemoved: false,
  author: "Ana Exemplo",
  at: "2027-02-11T17:32:00Z",
  ...changes,
});
