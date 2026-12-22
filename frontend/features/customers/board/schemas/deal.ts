import { z } from "zod";
import { invalidWhatsapp, isValidInternationalPhone } from "@/components/shared/international-phone";
import { invalidMoney, parseMoney } from "@/components/shared/money";
import type { LeadSource } from "@/features/customers/shared/components/lead-sources";
import { text } from "@/features/customers/shared/schemas/text";

export const personSchema = z.object({
  name: text(120).refine(Boolean, "Informe o nome."),
  whatsapp: z.string().refine(isValidInternationalPhone, invalidWhatsapp),
});

export const newDealSchema = z
  .object({
    contact: z.custom<{ id: string; name: string } | null>(),
    registering: z.boolean(),
    name: z.string().trim(),
    whatsapp: z.string(),
    intent: z.enum(["buy", "sell"]),
    source: z.custom<LeadSource | "">(),
    property_title: text(200),
    value: z.string().refine((value) => !value.trim() || parseMoney(value) !== undefined, invalidMoney),
  })
  .superRefine(({ contact, registering, name, whatsapp }, context) => {
    if (contact) return;
    if (!registering) {
      context.addIssue({ code: "custom", path: ["contact"], message: "Escolha um cliente ou cadastre um novo." });
      return;
    }
    const person = personSchema.safeParse({ name, whatsapp });
    person.error?.issues.forEach(({ path, message }) => context.addIssue({ code: "custom", path, message }));
  });
