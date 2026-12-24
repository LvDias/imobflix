import { z } from "zod";
import { invalidWhatsapp, isValidInternationalPhone } from "@/components/shared/international-phone";
import type { LeadSource } from "@/features/customers/shared/components/lead-sources";
import { text } from "@/features/customers/shared/schemas/text";

export type Customer = { id: string; name: string };

export const newOwnerSchema = (ownerIds: string[]) =>
  z
    .object({
      contact: z.custom<Customer | null>(),
      registering: z.boolean(),
      name: text(120),
      whatsapp: z.string(),
      source: z.custom<LeadSource | "">(),
    })
    .superRefine(({ contact, registering, name, whatsapp }, context) => {
      const refuse = (path: string, message: string) => context.addIssue({ code: "custom", path: [path], message });
      if (contact) {
        if (ownerIds.includes(contact.id)) refuse("contact", "Esta pessoa já é proprietária deste imóvel.");
        return;
      }
      if (!registering) {
        refuse("contact", "Escolha um cliente ou cadastre um novo.");
        return;
      }
      if (!name) refuse("name", "Informe o nome.");
      if (!isValidInternationalPhone(whatsapp)) refuse("whatsapp", invalidWhatsapp);
    });

export const registryNumberSchema = z.object({ registry_number: text(40) });
