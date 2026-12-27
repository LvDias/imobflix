import { z } from "zod";
import { invalidDate, isValidDate } from "@/components/shared/business-date";
import { invalidWhatsapp, isValidInternationalPhone } from "@/components/shared/international-phone";
import { invalidMoney, parseMoney } from "@/components/shared/money";
import type { PartyRole } from "@/features/customers/shared/components/history-text";
import type { LeadSource } from "@/features/customers/shared/components/lead-sources";
import { checkFee, feeShape } from "@/features/customers/shared/schemas/fee";
import { missingOwnership, ownership } from "@/features/customers/shared/schemas/ownership";
import { text } from "@/features/customers/shared/schemas/text";
import type { DealParty, Lead } from "../api/use-deal";

export const propertyUseLabels = { residential: "Residencial", commercial: "Comercial" };
export const intentLabels = { buy: "Comprar", sell: "Vender" };
export const rentalIntentLabels: typeof intentLabels = { buy: "Alugar", sell: "Colocar para alugar" };

const partiesPerRole = 20;
export const alreadyInDeal = "Esta pessoa já participa do negócio.";
const fullRole = "Este papel já tem o máximo de pessoas.";
const optionalMoney = z.string().refine((amount) => !amount.trim() || parseMoney(amount) !== undefined, invalidMoney);

export const propertySchema = z
  .object({
    ...feeShape,
    property_title: text(200),
    development: text(120),
    floor_plan: text(120),
    property_use: z.custom<keyof typeof propertyUseLabels | "">(),
    property_type: text(120),
    value: optionalMoney,
  })
  .superRefine(checkFee);

export const peopleSchema = z.object({
  assignee_ids: z.array(z.string()).max(20, "Escolha no máximo 20 responsáveis."),
  due_on: z.string().refine((date) => !date || isValidDate(date), invalidDate),
});

const roleSchema = (parties: DealParty[], contactId?: string) =>
  z
    .custom<PartyRole>()
    .refine(
      (role) =>
        parties.filter((party) => party.role === role && party.contact_id !== contactId).length < partiesPerRole,
      fullRole,
    );

export const partyRoleSchema = (parties: DealParty[], contactId: string) =>
  z.object({ role: roleSchema(parties, contactId) });

export const newPartySchema = (parties: DealParty[]) =>
  z
    .object({
      contact: z.custom<{ id: string; name: string } | null>(),
      registering: z.boolean(),
      name: text(120),
      whatsapp: z.string(),
      ownership,
      role: roleSchema(parties),
    })
    .superRefine(({ contact, registering, name, whatsapp, ownership }, context) => {
      const refuse = (path: string, message: string) => context.addIssue({ code: "custom", path: [path], message });
      if (contact) {
        if (parties.some(({ contact_id }) => contact_id === contact.id)) refuse("contact", alreadyInDeal);
        return;
      }
      if (!registering) {
        refuse("contact", "Escolha um cliente ou cadastre um novo.");
        return;
      }
      if (!name) refuse("name", "Informe o nome.");
      if (!isValidInternationalPhone(whatsapp)) refuse("whatsapp", invalidWhatsapp);
      if (ownership === "") refuse("ownership", missingOwnership);
    });

export const leadSchema = z.object({
  intent: z.custom<Lead["intent"]>(),
  source: z.custom<LeadSource | "">(),
  campaign: text(120),
  property_of_interest: text(200),
  down_payment: optionalMoney,
  desired_installment: optionalMoney,
  message: text(2000),
});

export const descriptionSchema = z.object({ description: text(10_000) });

export const contractSchema = z.object({
  contract_url: text(2000).refine(
    (url) => !url || (/^https:\/\/[^\s@\\]+$/i.test(url) && URL.canParse(url)),
    "Use um link que comece com https://.",
  ),
});

export const commentSchema = z.object({ text: text(2000).refine(Boolean, "Escreva o comentário.") });

export const itemSchema = z.object({ text: text(200).refine(Boolean, "Escreva o item.") });
