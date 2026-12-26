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

const gap = String.raw`[\s.()\-–]{0,3}`;
const personal = [
  String.raw`[\p{L}\d._%+\-]+@[\p{L}\d.\-]*[\p{L}\d]`,
  String.raw`[\p{L}\d._%+\-]+\s?@\s?[\p{L}\d\-]+(?:\.[\p{L}\d\-]+)+`,
  // CNPJ, with letters only when it has the bar.
  String.raw`(?<![\p{L}\d])[\dA-Z]{2}[.\s]?[\dA-Z]{3}[.\s]?[\dA-Z]{3}\s?\/\s?[\dA-Z]{4}[\-–.\s]?\d{2}(?!\d)`,
  String.raw`(?<!\d)\d{2}(?<cnpj>[.\s]?)\d{3}\k<cnpj>\d{3}[.\s]?\d{4}[\-–.\s]?\d{2}(?!\d)`,
  // CPF, also one with a wrong digit. The same mark twice: "120 350.000" is an area and a price.
  String.raw`(?<!\d)\d{3}(?<cpf>[.\s\-]?)\d{3}\k<cpf>\d{3}[.\s\-–/]{0,3}\d{2}(?!\d)`,
  // A phone of any country, then one of Brazil with its area code, in any grouping.
  String.raw`\+${gap}\d(?:${gap}\d){7,14}(?!\d)`,
  String.raw`(?<!\d)\(?(?:(?:00)?${gap}55${gap})?0?${gap}[1-9]${gap}[1-9](?:[\s.()\-–]{1,3}9(?:${gap}\d){8}|9\d{4}${gap}\d{4}|${gap}[2-9]\d{3}${gap}\d{4}|${gap}[2-5]\d(?:[\s.\-]\d{2}){3})(?!\d)`,
  // Without the area code.
  String.raw`(?<!\d)9[\s.\-]?\d{4}${gap}\d{4}(?!\d)`,
  String.raw`(?<!\d)9\d{2}(?<parts>[\s.\-])\d{3}\k<parts>\d{3}(?!\d)`,
  String.raw`(?<!\d)[2-9]\d{3}${gap}\d{4}(?!\d)`,
].join("|");
const price = String.raw`R\$\s*\d{1,9}(?:\.\d{3})*(?:,\d{2})?(?![\d.\-–]*\d)`;
const label = String.raw`(?:(?<!\p{L})(?:cpf|cnpj|telefone|tel|fone|celular|cel|whatsapp|whats|wpp|zap|e-?mail|contato)(?!\p{L})[\s:.\-/]*)*`;
const personalOrPrice = new RegExp(`(${price})|${label}(${personal})`, "giu");
const loose = String.raw`(?:[\s,;:.\-–/|()]|(?<!\p{L})(?:e|ou)(?!\p{L}))+`;
const looseEnds = new RegExp(`^${loose}|${loose}$`, "giu");

// "2500-3500", "2026-2027" and "25000000" are a range, years and a price more often than a phone.
const isCommonNumber = (found: string) =>
  /^[1-9]\d00\D+[1-9]\d00$/.test(found) || /^(?:19|20)\d{2}\D+(?:19|20)\d{2}$/.test(found) || /^\d{3}0{5}$/.test(found);

// For a text that somebody else wrote and that goes to a search by itself. What the person types is for `staysOutOfAddress`.
export function withoutPersonalData(text: string) {
  let hasRemoved = false;
  const rest = text.replace(personalOrPrice, (all, kept: string | undefined, found: string) => {
    if (kept || isCommonNumber(found)) return all;
    hasRemoved = true;
    return " ";
  });
  if (!hasRemoved) return text;
  return rest.replace(looseEnds, "").replace(/\s+([,;.])/g, "$1").replace(/([,;])[,;]+/g, "$1").replace(/\s+/g, " ");
}
