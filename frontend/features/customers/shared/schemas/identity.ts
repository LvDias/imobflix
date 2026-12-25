import { z } from "zod";
import { invalidDocument, isValidDocument, type DocumentType } from "@/components/shared/document-number";
import { isState, notAState } from "@/lib/states";
import { text } from "./text";

const shortText = text(120);

function isValidRg(rg: string) {
  const characters = rg.replace(/[.\-/\s]/g, "");
  return /^(?=.*\d)[\da-z]{1,20}$/i.test(characters);
}

export const documentSchema = (type: DocumentType) =>
  z
    .string()
    .trim()
    .nullable()
    .refine((document) => !document || isValidDocument(type, document), invalidDocument[type]);

export const rgSchema = z
  .string()
  .trim()
  .nullable()
  .refine((rg) => !rg || isValidRg(rg), "RG inválido. Confira os caracteres.");

export const rgIssuerSchema = shortText;

export const addressSchema = z.object({
  zip_code: z
    .string()
    .refine((zipCode) => !zipCode || /^\d{5}-\d{3}$/.test(zipCode), "CEP inválido. Informe os 8 números."),
  street: shortText,
  number: shortText,
  complement: shortText,
  district: shortText,
  city: shortText,
  state: z.string().refine((state) => !state || isState(state), notAState),
});

export type AddressValues = z.input<typeof addressSchema>;
export type IdentityValues = { document: string | null; rg: string | null; rg_issuer: string };
