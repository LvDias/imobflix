import { z } from "zod";
import { invalidWhatsapp, isValidInternationalPhone } from "@/components/shared/international-phone";
import type { LeadSource } from "@/features/customers/shared/components/lead-sources";
import { missingOwnership, ownership } from "@/features/customers/shared/schemas/ownership";
import { text } from "@/features/customers/shared/schemas/text";

// `isUnseen`: the id is only a reference, and the API does not let this person take them out.
export type Customer = { id: string; name: string; isUnseen?: boolean };

export const newOwnerSchema = (ownerIds: string[]) =>
  z
    .object({
      contact: z.custom<Customer | null>(),
      registering: z.boolean(),
      name: text(120),
      whatsapp: z.string(),
      ownership,
      source: z.custom<LeadSource | "">(),
    })
    .superRefine(({ contact, registering, name, whatsapp, ownership }, context) => {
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
      if (ownership === "") refuse("ownership", missingOwnership);
    });

export const registryNumberSchema = z.object({ registry_number: text(40) });
