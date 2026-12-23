import type { Catalog } from "../shared/api/use-catalog";
import { accountSource } from "./options";

const keyOf = (bookId: string) => `finance:last-account:${bookId}`;

export function lastSource(bookId: string, { accounts }: Catalog) {
  const id = localStorage.getItem(keyOf(bookId));
  return accounts.some((account) => account.id === id) && id ? accountSource(id) : "";
}

export function rememberAccount(bookId: string, accountId: string | null) {
  if (accountId) localStorage.setItem(keyOf(bookId), accountId);
}
