import { toContactQuery } from "@/features/customers/shared/components/contact-search";

export function staysOutOfAddress(text: string) {
  if (!("text" in toContactQuery(text))) return true;
  const digits = text.replace(/\D/g, "");
  if (text.includes(".") && /^[\d.\-/\s]+$/.test(text)) return true;
  const phone = /^\+?[\d\s()-]+$/.test(text) && (text.startsWith("+") || /^\d{2}9\d{8}$/.test(digits));
  return digits.length >= 9 && !phone;
}
