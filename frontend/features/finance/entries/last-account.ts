import type { Catalog } from "../shared/api/use-catalog";
import { accountSource } from "./options";

const keyOf = (bookId: string) => `finance:last-account:${bookId}`;

// Only a suggestion: where the browser blocks localStorage, the person chooses the account.
function lastAccount(bookId: string) {
  try {
    return localStorage.getItem(keyOf(bookId));
  } catch {
    return null;
  }
}

export function lastSource(bookId: string, { accounts }: Catalog) {
  const id = lastAccount(bookId);
  return accounts.some((account) => account.id === id) && id ? accountSource(id) : "";
}

export function rememberAccount(bookId: string, accountId: string | null) {
  try {
    if (accountId) localStorage.setItem(keyOf(bookId), accountId);
  } catch {}
}
