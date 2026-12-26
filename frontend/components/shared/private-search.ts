import { isValidDocument } from "@/components/shared/document-number";

export type ContactQuery = { text: string } | { document: string } | { documentOrWhatsapp: string };

export function toContactQuery(text: string): ContactQuery {
  if (!isValidDocument("cpf", text) && !isValidDocument("cnpj", text)) return { text };
  const couldBePhone = !text.includes(".") && /^\d{2}9\d{8}$/.test(text.replace(/\D/g, ""));
  return couldBePhone ? { documentOrWhatsapp: text } : { document: text };
}

// The shape of a CNPJ, which may have letters. A common text such as "Sobrados/casa 12" has it too: the check digits tell
// them apart. With every mark in its place, or none and six digits at the end, it is one even with a wrong digit.
const cnpjShape = /(?<![\p{L}\d])(?=([\dA-Z]{2}[.\-–\s]?[\dA-Z]{3}[.\-–\s]?[\dA-Z]{3}[\s/.\-–]{0,3}[\dA-Z]{4}[\-–.\s]{0,3}\d{2})(?![\p{L}\d]))/giu;
const markedCnpj = /^.{2}\..{3}\..{3}\/.{4}[\-–]?\d{2}$/;
const bareCnpj = /^(?=.*[A-Z])[\dA-Z]{8}\d{6}$/i;
// "mariasil150390@exemplo.com" has the shape too.
const isWord = /^(?=.*[A-Z])[\dA-Z]+$/i;
const isInEmail = (text: string, start: number, end: number) =>
  /^[\p{L}\d._%+\-]*@/u.test(text.slice(end)) || /@[\p{L}\d.\-]*$/u.test(text.slice(0, start));
const digitRun = /(?<!\d)\d(?:[\s.\-–/]{0,3}\d)*/g;

function cnpjsIn(text: string) {
  return [...text.matchAll(cnpjShape)]
    .map(({ 1: found = "", index }) => ({ found, index }))
    .filter(({ found, index }) => !isWord.test(found) || !isInEmail(text, index, index + found.length))
    .filter(({ found }) => markedCnpj.test(found) || bareCnpj.test(found) || isValidDocument("cnpj", found.replaceAll("–", "-")));
}

const hasDocument = (text: string) =>
  cnpjsIn(text).length > 0 ||
  (text.match(digitRun) ?? []).some((run) => isValidDocument("cpf", run.replace(/\D/g, "")));

// An amount with thousands: "1.350.000", "350.000", "529.982,47". Without cents, "529.982" may also be a CPF being typed,
// and "12.345" a CNPJ: these are an amount only when they end in 00. Three groups of three digits are never one.
const amount =
  /(?<![\d.,\-/])(?!\d{3}\.\d{3}\.\d{3})(?:\d(?:\.\d{3})+(?:,\d{1,2})?|\d{2,3}(?:\.\d{3})+(?:,\d{1,2}|(?<=00)))(?![\d]|[.,\-/]\d)/g;
const isWordWithNumber = (text: string) => /^[\p{L}\-/.]+\d{1,3}$/u.test(text) && /\p{L}{4}/u.test(text);

export function staysOutOfAddress(typed: string) {
  if (!("text" in toContactQuery(typed.trimStart())) || hasDocument(typed)) return true;
  const text = typed.replace(amount, " ").trimStart();
  if (hasDocument(text)) return true;
  const digits = text.replace(/\D/g, "");
  if (text.includes(".") && /^[\d.\-/\s]+$/.test(text)) return true;
  const code = text.replace(/[.\-/]/g, "");
  if (!isWordWithNumber(text) && /^[a-z\d]{9,14}$/i.test(code) && /\d/.test(code) && /[a-z]/i.test(code)) return true;
  const phone = /^\+?[\d\s()-]+$/.test(text) && (/^[+(]/.test(text) || /^\d{2}9\d{8}$/.test(digits));
  if (phone) return false;
  if (/^\d[\d.\-/\s]*$/.test(text) || /^\d[\da-z.\-/]*$/i.test(text)) return true;
  // A CPF that is still being typed after a name.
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
  // Where a CNPJ was.
  "\uFFFC",
  // A CNPJ with a wrong digit, only of numbers.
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
  const marked = cnpjsIn(text).reduce((left, { found }) => left.replace(found, "\uFFFC"), text);
  const rest = marked.replace(personalOrPrice, (all, kept: string | undefined, found: string) => {
    if (kept || isCommonNumber(found)) return all;
    hasRemoved = true;
    return " ";
  });
  if (!hasRemoved) return text;
  return rest.replace(looseEnds, "").replace(/\s+([,;.])/g, "$1").replace(/([,;])[,;]+/g, "$1").replace(/\s+/g, " ");
}
