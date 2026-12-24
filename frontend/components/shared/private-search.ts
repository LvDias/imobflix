import { isValidDocument } from "@/components/shared/document-number";

export type ContactQuery = { text: string } | { document: string } | { documentOrWhatsapp: string };

export function toContactQuery(text: string): ContactQuery {
  if (!isValidDocument("cpf", text) && !isValidDocument("cnpj", text)) return { text };
  const couldBePhone = !text.includes(".") && /^\d{2}9\d{8}$/.test(text.replace(/\D/g, ""));
  return couldBePhone ? { documentOrWhatsapp: text } : { document: text };
}

export function staysOutOfAddress(typed: string) {
  const text = typed.trimStart();
  if (!("text" in toContactQuery(text))) return true;
  const digits = text.replace(/\D/g, "");
  if (text.includes(".") && /^[\d.\-/\s]+$/.test(text)) return true;
  const code = text.replace(/[.\-/]/g, "");
  if (/^[a-z\d]{9,14}$/i.test(code) && /\d/.test(code) && /[a-z]/i.test(code)) return true;
  const phone = /^\+?[\d\s()-]+$/.test(text) && (/^[+(]/.test(text) || /^\d{2}9\d{8}$/.test(digits));
  if (phone) return false;
  if (/^\d[\d.\-/\s]*$/.test(text) || /^\d[\da-z.\-/]*$/i.test(text)) return true;
  // A CPF that is still being typed after a name. "Lote 250.000" looks the same and stays out too.
  if (/(?<![\d.])\d{3}\.\d/.test(text)) return true;
  return digits.length >= 9;
}

export function searchRefusal(text: string, canSeeDocuments: boolean) {
  const query = toContactQuery(text);
  const unfinished = "text" in query && staysOutOfAddress(text);
  if (!unfinished && (canSeeDocuments || !("document" in query))) return;
  const reason = canSeeDocuments
    ? "Digite o CPF ou CNPJ completo, sem outras palavras."
    : "Você não pode buscar por CPF ou CNPJ. Use nome, WhatsApp ou e-mail.";
  return unfinished ? `${reason} Para telefone, comece com o DDD entre parênteses.` : reason;
}
