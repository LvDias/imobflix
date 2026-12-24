import { z } from "zod";
import { requiredField } from "@/components/shared/messages";
import { allTags, isListed, type Tags } from "@/components/shared/tags";
import { text } from "@/features/customers/shared/schemas/text";

export const maxSites = 10;

const invalidSite = "Use um endereço que comece com https://";

function originOf(address: string) {
  if (!URL.canParse(address)) return undefined;
  const { protocol, hostname, origin } = new URL(address);
  return protocol === "https:" && /^[a-z\d-]+(\.[a-z\d-]+)+$/.test(hostname) ? origin : undefined;
}

export const toSite = (address: string) => originOf(address) ?? address;

export function siteProblem(sites: Tags) {
  const site = sites.draft.trim();
  if (!site) return undefined;
  if (!originOf(site)) return invalidSite;
  if (!isListed(sites) && sites.items.length >= maxSites) return `Adicione no máximo ${maxSites} endereços.`;
}

export const intentLabels = { buy: "Quero comprar", sell: "Quero vender" };

export const suggestedConsent =
  "Autorizo [seu nome ou imobiliária] a guardar os dados deste formulário, inclusive no sistema Imobflix, para falar comigo sobre imóveis por WhatsApp, telefone ou e-mail. Posso pedir a exclusão a qualquer momento por [seu contato].";

export const leadFormSchema = z.object({
  name: text(120).refine(Boolean, "Dê um nome ao formulário."),
  intent: z.enum(["buy", "sell"], "Escolha uma opção."),
  sites: z
    .object({ items: z.array(z.string()), draft: z.string() })
    .transform((sites) => ({ ...sites, draft: toSite(sites.draft.trim()) }))
    .superRefine((sites, context) => {
      const message = siteProblem(sites) ?? (allTags(sites).length === 0 ? requiredField : undefined);
      if (message) context.addIssue({ code: "custom", message });
    })
    .transform(allTags),
  consent_text: text(2000)
    .refine(Boolean, "Escreva o texto de autorização.")
    .refine((consent) => !/\[\s*seu\b[^\]]*\]/i.test(consent), "Troque [seu nome ou imobiliária] e [seu contato] pelos seus dados."),
  policy_url: text(500)
    .refine((url) => !url || (url.startsWith("https://") && URL.canParse(url)), "Use um endereço que comece com https://.")
    .refine((url) => !/["'<>]/.test(url), "Use um link sem aspas nem os sinais < e >.")
    .transform((url) => url || null),
});
