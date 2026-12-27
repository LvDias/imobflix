import { describe, expect, it, onTestFinished, vi } from "vitest";
import { businessDate } from "@/components/shared/business-date";
import { dateOfInstallment, installmentsText, readInstallments } from "../shared/installments";
import { marksOf, statusFor } from "./options";
import { entrySchema, type EntryInput } from "./schemas/entry";
import { suggestedCategories, suggestedDescription } from "../shared/suggestions";
import { allBooks, card, entryOf, marketing } from "./test-scene";

vi.mock("next/navigation", () => ({ usePathname: () => "", useSearchParams: () => new URLSearchParams(), useRouter: () => ({}) }));

const input = (more: Partial<EntryInput> = {}): EntryInput => ({
  type: "expense",
  amount: "100",
  description: "Anúncio",
  category: marketing,
  source: "",
  date: "2026-01-10",
  status: "",
  subcategory: "",
  payment_method: "pix",
  split: false,
  installments: "",
  frequency: "once",
  note: "",
  ...more,
});

const problemsOf = (more: Partial<EntryInput>) =>
  entrySchema.safeParse(input(more)).error?.issues.map(({ path, message }) => [path[0], message]);

describe("installments", () => {
  it("puts the leftover cents in the first part and keeps the original day", () => {
    expect(installmentsText(10_000, 3, "2026-12-22")).toBe(
      "3 parcelas: a 1ª de R$\u00a033,34 e as outras de R$\u00a033,33. De 22/12/2026 a 22/02/2027.",
    );
    expect(installmentsText(10_000, 4, "2026-12-22")).toBe("4 parcelas de R$\u00a025,00. De 22/12/2026 a 22/03/2027.");
    expect(installmentsText(2, 3, "2026-12-22")).toBe("O valor é baixo demais para 3 parcelas.");
    expect([1, 2, 4].map((index) => dateOfInstallment("2026-10-31", index))).toEqual([
      "2026-11-30",
      "2026-12-31",
      "2027-02-28",
    ]);
  });

  it("accepts from 2 to 120", () => {
    expect(["1", "2", "120", "121", "2,5", ""].map((text) => readInstallments(text))).toEqual([undefined, 2, 120, undefined, undefined, undefined]);
  });

  it("points the field that is wrong, even with another error in the form", () => {
    expect(problemsOf({ amount: "", split: true, installments: "1" })).toEqual([
      ["amount", "Preencha este campo."],
      ["installments", "Informe de 2 a 120 parcelas."],
    ]);
    expect(problemsOf({ amount: "0,02", split: true, installments: "3" })).toEqual([
      ["installments", "O valor é baixo demais para 3 parcelas."],
    ]);
    expect(problemsOf({ description: "a".repeat(195), split: true, installments: "12" })?.[0][0]).toBe("description");
    expect(problemsOf({ amount: "", description: "a".repeat(195), split: true, installments: "12" })).toHaveLength(2);
    expect(problemsOf({ description: "a".repeat(200) })).toBeUndefined();
  });
});

describe("status", () => {
  it("follows the date until someone chooses, and the card never settles", () => {
    vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
    onTestFinished(() => void vi.useRealTimers());
    const source = `cartao-${card}`;
    expect(statusFor({ status: "", date: businessDate(), source: "" })).toBe("settled");
    expect(statusFor({ status: "", date: businessDate(1), source: "" })).toBe("pending");
    expect(statusFor({ status: "settled", date: businessDate(1), source: "" })).toBe("settled");
    expect(statusFor({ status: "settled", date: businessDate(), source })).toBe("pending");
    expect(statusFor({ status: "cancelled", date: businessDate(), source })).toBe("cancelled");
  });

  it("sends card and method together", () => {
    const { fields } = entrySchema.parse(input({ source: `cartao-${card}`, payment_method: "boleto" }));
    expect(fields).toMatchObject({ card, account: null, payment_method: "credit_card", status: "pending" });
  });
});

describe("marks and suggestions", () => {
  it("names where an entry came from, but nothing of a hidden side", () => {
    expect(marksOf(entryOf("a"))).toEqual([]);
    expect(marksOf(entryOf("a", { origin: "transfer", transfer_id: "t", payment_method: "transfer" }))).toEqual(["Transferência"]);
    expect(marksOf(entryOf("a", { origin: "transfer", transfer_id: "t", payment_method: "other" }))).toEqual(["Gasto pessoal"]);
    expect(marksOf(entryOf("a", { origin: "charge", invoice_payment_id: "p" }))).toEqual(["Fatura paga", "Cobrança"]);
    expect(marksOf(entryOf("a", { origin: "transfer", has_hidden_side: true }))).toEqual([]);
    expect(marksOf(entryOf("a", { origin: "commission_share", is_linked: true }))).toEqual(["Repasse"]);
    expect(marksOf(entryOf("a", { origin: "rental_fee" }))).toEqual(["Taxa de aluguel"]);
  });

  it("suggests categories only between a company and a personal book", () => {
    const [business, personal] = allBooks;
    expect(suggestedCategories(business, personal)).toEqual({ sender: "Retiradas dos sócios", receiver: "Outras receitas" });
    expect(suggestedCategories(personal, business)).toEqual({ sender: "Empresa", receiver: "Aportes dos sócios" });
    expect(suggestedCategories(business, business)).toEqual({});
    expect(suggestedDescription(business, personal)).toBe("Retirada para Pessoal Exemplo");
    expect(suggestedDescription(personal, business)).toBe("Aporte de Pessoal Exemplo");
  });
});
