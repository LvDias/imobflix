import { z } from "zod";
import { businessDate, invalidDate, isValidDate } from "@/components/shared/business-date";
import { invalidWhatsapp, isValidInternationalPhone } from "@/components/shared/international-phone";
import type { ContactProfile } from "@/features/customers/shared/components/contact-profiles";
import type { LeadSource } from "@/features/customers/shared/components/lead-sources";
import { documentSchema, rgIssuerSchema, rgSchema } from "@/features/customers/shared/schemas/identity";
import { text } from "@/features/customers/shared/schemas/text";
import type { DocumentType } from "@/components/shared/document-number";
import type { Contact } from "../api/use-contacts";

export const maritalStatusLabels = {
  single: "Solteiro(a)",
  married: "Casado(a)",
  stable_union: "União estável",
  divorced: "Divorciado(a)",
  separated: "Separado(a)",
  widowed: "Viúvo(a)",
};

export const legalBasisLabels = {
  consent: "Consentimento",
  pre_contract: "Procedimentos para contrato",
  legitimate_interest: "Interesse legítimo",
};

const person = {
  name: text(120).refine(Boolean, "Informe o nome."),
  whatsapp: z.string().refine(isValidInternationalPhone, invalidWhatsapp),
  email: z
    .string()
    .trim()
    .refine(
      (email) => !email || z.email().max(254).safeParse(email).success,
      "Informe um e-mail válido, como nome@exemplo.com.",
    ),
};
const profiles = z.array(z.custom<ContactProfile>());
const labels = z.array(z.string());
const source = z.custom<LeadSource | "">();
const notes = text(2000);

export const newContactSchema = z.object({
  contact_type: z.enum(["person", "company"]),
  ...person,
  profiles,
  labels,
  source,
  notes,
});

export const contactSchema = z.object(person);

export const documentsSchema = (type: DocumentType) =>
  z.object({ document: documentSchema(type), rg: rgSchema, rg_issuer: rgIssuerSchema });

export const personalSchema = z.object({
  birth_date: z
    .string()
    .refine((date) => !date || isValidDate(date), invalidDate)
    .refine((date) => !isValidDate(date) || date <= businessDate(), "Informe uma data que já passou."),
  marital_status: z.custom<NonNullable<Contact["marital_status"]> | "">(),
  profession: text(120),
});

export const profileSchema = z.object({
  profiles,
  labels,
  source,
  first_contact_on: z.string().refine(isValidDate, invalidDate),
  legal_basis: z.custom<Contact["legal_basis"]>(),
  notes,
});
