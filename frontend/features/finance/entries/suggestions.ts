import type { Book } from "../shared/api/use-books";

export const companyContribution = "Aportes dos sócios";
export const personalExpense = "Empresa";

export function suggestedCategories(sender: Book, receiver: Book): { sender?: string; receiver?: string } {
  if (sender.kind === "business" && receiver.kind === "personal") {
    return { sender: "Retiradas dos sócios", receiver: "Outras receitas" };
  }
  if (sender.kind === "personal" && receiver.kind === "business") {
    return { sender: personalExpense, receiver: companyContribution };
  }
  return {};
}

export function suggestedDescription(sender: Book, receiver: Book) {
  if (sender.kind === receiver.kind) return `Transferência para ${receiver.name}`;
  return sender.kind === "business" ? `Retirada para ${receiver.name}` : `Aporte de ${sender.name}`;
}
