export type DocumentType = "cpf" | "cnpj";

export const documentLabels: Record<DocumentType, string> = { cpf: "CPF", cnpj: "CNPJ" };

export const invalidDocument: Record<DocumentType, string> = {
  cpf: "CPF inválido. Confira os números.",
  cnpj: "CNPJ inválido. Confira os caracteres.",
};

const weights: Record<DocumentType, number[]> = {
  cpf: [11, 10, 9, 8, 7, 6, 5, 4, 3, 2],
  cnpj: [6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2],
};
const shapes: Record<DocumentType, RegExp> = { cpf: /^\d{11}$/, cnpj: /^[\dA-Z]{12}\d{2}$/ };

const separators: Record<DocumentType, Record<number, string>> = {
  cpf: { 3: ".", 6: ".", 9: "-" },
  cnpj: { 2: ".", 5: ".", 8: "/", 12: "-" },
};

export function formatDocument(type: DocumentType, value: string) {
  const characters = value.toUpperCase().replace(type === "cpf" ? /\D/g : /[^\dA-Z]/g, "");
  return [...characters.slice(0, weights[type].length + 1)]
    .map((character, i) => (separators[type][i] ?? "") + character)
    .join("");
}

export function isValidDocument(type: DocumentType, value: string) {
  const number = value.toUpperCase().replace(/[.\-/\s]/g, "");
  if (!shapes[type].test(number) || new Set(number).size === 1) return false;
  return [number.length - 2, number.length - 1].every((position) => {
    const used = weights[type].slice(-position);
    const sum = used.reduce((total, weight, i) => total + (number.charCodeAt(i) - 48) * weight, 0);
    const digit = sum % 11 < 2 ? 0 : 11 - (sum % 11);
    return Number(number[position]) === digit;
  });
}
