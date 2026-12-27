import { z } from "zod";
import { invalidWhatsapp, isValidInternationalPhone } from "@/components/shared/international-phone";
import { missingOwnership, ownership } from "@/features/customers/shared/schemas/ownership";
import { text } from "@/features/customers/shared/schemas/text";

export type Customer = { id: string; name: string };

const reason = text(500);

export const referralSchema = (contactId: string, isChange: (contact: Customer | null) => boolean) =>
  z
    .object({
      contact: z.custom<Customer | null>(),
      registering: z.boolean(),
      name: text(120),
      whatsapp: z.string(),
      ownership,
      note: text(500),
      reason,
    })
    .superRefine(({ contact, registering, name, whatsapp, ownership, reason }, context) => {
      const refuse = (path: string, message: string) => context.addIssue({ code: "custom", path: [path], message });
      if (contact?.id === contactId) refuse("contact", "Escolha outra pessoa: ninguém indica a si mesmo.");
      if (!contact && !registering) refuse("contact", "Escolha um cliente ou cadastre um novo.");
      if (!contact && registering) {
        if (!name) refuse("name", "Informe o nome.");
        if (!isValidInternationalPhone(whatsapp)) refuse("whatsapp", invalidWhatsapp);
        if (ownership === "") refuse("ownership", missingOwnership);
      }
      if (isChange(contact) && !reason) refuse("reason", "Conte o motivo da troca.");
    });

export const referralReasonSchema = z.object({ reason: reason.refine(Boolean, "Conte o motivo.") });
