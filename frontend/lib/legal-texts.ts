import { brandName } from "./brand";

// A string is a paragraph, and a list of them is a list. Only the first section may go without a title.
export type LegalText = { title?: string; body: (string | string[])[] }[];
export type LegalDocument = "terms" | "privacy";

const provisional: LegalText = [
  { body: [`Texto provisório. A versão final será publicada antes da abertura do ${brandName}.`] },
];

// By the number in legal.ts. Apart from it, so that only the pages of the texts carry them. A published text never changes.
export const legalTexts: Record<string, Record<LegalDocument, LegalText>> = {
  "0.1": { terms: provisional, privacy: provisional },
};
