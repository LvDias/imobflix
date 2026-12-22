import { z } from "zod";
import { invalidDocument, isValidDocument } from "@/components/shared/document-number";
import { tagsSchema } from "@/components/shared/tags";

const text = (max: number) =>
  z
    .string()
    .trim()
    .refine((value) => [...value].length <= max, `Use no máximo ${max.toLocaleString("pt-BR")} caracteres.`);
const matching = (schema: z.ZodType<string, string>, pattern: RegExp, message: string) =>
  schema.refine((value) => !value || pattern.test(value), message);
const code = (message: string) => matching(text(20), /^(?=.*\d)[a-z\d ./-]+$/i, message);

const webAddress = /^(https?:\/\/)?[\p{L}\p{N}-]+(\.[\p{L}\p{N}-]+)+([/?#][^\s"<>\\]*)?$/iu;

const socialAddress = text(300).superRefine((value, context) => {
  if (/[:/]/.test(value)) {
    if (!webAddress.test(value)) {
      context.addIssue({ code: "custom", message: "Informe um endereço válido, como www.exemplo.com.br." });
    }
  } else if (/\s/.test(value)) {
    context.addIssue({ code: "custom", message: "Informe o endereço ou o nome do perfil, sem espaços." });
  } else if ([...value].length > 60) {
    context.addIssue({ code: "custom", message: "Use no máximo 60 caracteres." });
  }
});

export const identificationSchema = z
  .object({
    full_name: text(120),
    professional_name: text(120),
    document_type: z.enum(["cpf", "cnpj"]),
    document: z.string().nullable(),
  })
  .superRefine(({ document_type, document }, context) => {
    if (document && !isValidDocument(document_type, document)) {
      context.addIssue({ code: "custom", path: ["document"], message: invalidDocument[document_type] });
    }
  });

export const creciSchema = z.object({
  number: code("Número do CRECI inválido. Digite como está na sua carteira."),
  state: z.string(),
  type: z.string(),
  status: z.string(),
  agency: text(120),
  position: text(120),
});

export const contactSchema = z.object({
  zip_code: matching(z.string(), /^\d{5}-\d{3}$/, "CEP inválido. Informe os 8 números."),
  street: text(120),
  number: text(20),
  complement: text(120),
  district: text(120),
  city: text(120),
  state: z.string(),
  phones: z.array(
    z.object({
      number: matching(z.string(), /^\(\d{2}\) \d{4,5}-\d{4}$/, "Informe um telefone do Brasil com DDD."),
    }),
  ),
  website: matching(text(300), webAddress, "Informe um endereço válido, como www.exemplo.com.br."),
  social_links: z.array(
    z.object({ network: text(20), address: socialAddress }).superRefine(({ network, address }, context) => {
      if (address && !network) {
        context.addIssue({ code: "custom", path: ["network"], message: "Informe a rede social." });
      }
      if (network && !address) {
        context.addIssue({ code: "custom", path: ["address"], message: "Informe o endereço do perfil." });
      }
    }),
  ),
});

export const serviceAreaSchema = z.object({
  cities: tagsSchema,
  neighborhoods: tagsSchema,
  specialties: tagsSchema,
});

export const presentationSchema = z.object({
  presentation: text(2000),
  languages: tagsSchema,
  experience: text(2000),
});

export const pixTypes = ["cpf", "cnpj", "email", "phone", "random"] as const;
export type PixType = (typeof pixTypes)[number];

function pixProblem(type: PixType | "", key: string) {
  switch (type) {
    case "cpf":
    case "cnpj":
      return isValidDocument(type, key) ? undefined : invalidDocument[type];
    case "email":
      return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(key)
        ? undefined
        : "Informe um e-mail válido, como nome@exemplo.com.";
    case "phone":
      return /^\(\d{2}\) 9\d{4}-\d{4}$/.test(key) ? undefined : "Informe um celular do Brasil com DDD.";
    case "random":
      return /^[\da-f]{8}-?([\da-f]{4}-?){3}[\da-f]{12}$/i.test(key)
        ? undefined
        : "Chave aleatória inválida. Copie do seu banco.";
  }
}

export const bankDetailsSchema = z
  .object({
    bank_name: text(120).nullable(),
    bank_branch: code("Agência inválida. Confira os números.").nullable(),
    bank_account: code("Conta inválida. Informe os números com o dígito.").nullable(),
    bank_account_type: z.string().nullable(),
    pix_type: z.enum(["", ...pixTypes]),
    pix_key: z.string().trim().nullable(),
  })
  .superRefine(({ pix_type, pix_key }, context) => {
    const message = pix_key && pixProblem(pix_type, pix_key);
    if (message) context.addIssue({ code: "custom", path: ["pix_key"], message });
  });
