import { z } from "zod";
import { invalidWhatsapp, isValidInternationalPhone } from "@/components/shared/international-phone";

const text = (max: number) =>
  z
    .string()
    .trim()
    .refine((value) => [...value].length <= max, `Use no máximo ${max.toLocaleString("pt-BR")} caracteres.`);

export const addressRule =
  "Use só letras sem acento, números e hífen, sem começar nem terminar com hífen.";
export const addressSchema = z.object({
  address: z
    .string()
    .trim()
    .toLowerCase()
    .refine((address) => address.length >= 3 && address.length <= 40, "Use de 3 a 40 caracteres.")
    .refine((address) => /^[a-z\d]+(-[a-z\d]+)*$/.test(address), addressRule)
    .refine((address) => /[a-z]/.test(address), "Use pelo menos uma letra."),
});

// The same as the server, which refuses to turn on, or to save while on, a suggested text that nobody finished.
const owners = ["seu", "sua", "seus", "suas"];
const orders = ["preencha", "preencher", "insira", "inserir", "escreva", "escrever", "coloque", "colocar", "completar"];
const fields = [
  "nome", "contato", "telefone", "celular", "whatsapp", "e-mail", "email", "endereco", "cidade", "bairro", "creci",
  "imobiliaria", "empresa",
];

export const contactMark = "[seu contato]";

export function unfinished(value: string | null | undefined) {
  return (value?.match(/\[[^[\]]*\]/g) ?? []).find((part) => {
    const inside = part.slice(1, -1);
    if ([...inside].length > 60) return false;
    const words = inside
      .normalize("NFD")
      .replace(/\p{Mark}/gu, "")
      .toLowerCase()
      .split(/[^a-z\d]+/)
      .filter(Boolean);
    const first = words[0] ?? "";
    const isBlank = /^[._…xX]{2,}$/.test(inside.trim());
    return isBlank || owners.includes(first) || orders.includes(first) || fields.includes(words.join("-"));
  });
}

export function unfinishedText(value: string | null | undefined) {
  const part = unfinished(value);
  if (!part) return undefined;
  return part === contactMark ? `Troque ${part} por um telefone ou e-mail.` : `Troque ${part} pelo seu texto.`;
}

export const lookSchema = z.object({
  accent: z.enum(["black", "gray", "red", "orange", "mustard", "green", "blue", "purple", "pink"]),
  portrait: z.enum(["yes", "no"]),
  headline: text(120).superRefine((headline, context) => {
    const message = unfinishedText(headline);
    if (message) context.addIssue({ code: "custom", message });
  }),
});

export const contactSchema = z
  .object({
    whatsapp: z.string().refine((phone) => !phone || isValidInternationalPhone(phone), invalidWhatsapp),
    is_active: z.boolean(),
    consent_text: text(2000),
    policy_url: text(500)
      .refine((url) => !url || (url.startsWith("https://") && URL.canParse(url)), "Use um endereço que comece com https://.")
      .refine((url) => !/["'<>]/.test(url), "Use um link sem aspas nem os sinais < e >."),
  })
  .superRefine(({ consent_text, is_active, whatsapp }, context) => {
    const refuse = (path: string, message: string) => context.addIssue({ code: "custom", path: [path], message });
    if (!whatsapp && !is_active) {
      refuse("whatsapp", "Deixe pelo menos um jeito de falar com você: o WhatsApp ou o formulário.");
    }
    // Off, the form is not on the page, and neither are its fields.
    const problem = consent_text ? unfinishedText(consent_text) : "Escreva o texto da autorização.";
    if (is_active && problem) refuse("consent_text", problem);
  });

export const suggestedConsent = (name: string) =>
  `Autorizo ${name} a guardar os dados deste formulário, inclusive no sistema Imobflix, para falar comigo sobre imóveis por WhatsApp, telefone ou e-mail. Posso pedir a exclusão a qualquer momento por ${contactMark}.`;

export const listingSchema = z.object({
  title: text(200),
  description: text(5000),
  photos: z.array(z.object({ photo_id: z.string(), is_chosen: z.boolean(), caption: text(120) })),
  is_checked: z.boolean().refine(Boolean, "Marque que você conferiu."),
});
