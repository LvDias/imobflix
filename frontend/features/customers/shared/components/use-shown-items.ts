import { useState } from "react";
import { useErasureItems } from "../api/use-erasures";

type Items = NonNullable<ReturnType<typeof useErasureItems>["data"]>;

const changed = "O que será apagado mudou. Confira a lista e confirme de novo.";
const unread = "O que será apagado mudou. Não foi possível carregar a lista nova: digite a senha e tente de novo.";

// What erasing the whole customer takes of the properties. The API refuses what is not on the screen, so only `shown` is sent.
export function useShownItems(contactId: string, enabled = true) {
  const query = useErasureItems(contactId, enabled);
  const [shown, setShown] = useState<Items>();
  // Each notice takes the focus again, also with the same words.
  const [notice, setNotice] = useState<{ text: string; count: number }>();
  const say = (text: string) => setNotice((last) => ({ text, count: (last?.count ?? 0) + 1 }));
  if (query.data && query.data !== shown) {
    if (shown && JSON.stringify(shown) !== JSON.stringify(query.data)) say(changed);
    setShown(query.data);
  }
  return {
    query,
    shown,
    isEmpty: shown !== undefined && Object.values(shown).every((list) => list.length === 0),
    notice,
    // After a refusal. Nothing is sent again without another click.
    async readWhatChanged() {
      const { isSuccess } = await query.refetch();
      say(isSuccess ? changed : unread);
    },
  };
}

// The parts of WhatHappensToProperties that a button says before it erases.
export const erasedPropertiesParts = (id: string) =>
  ["", "-authorizations", "-rentals", "-units", "-files"].map((part) => `${id}${part}`).join(" ");
