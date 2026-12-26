import { api } from "@/lib/api/client";
import { answer } from "./answer";

// Files and follow-ups come empty, and not refused, to who does not see the customer or the deal any more. Asked after the
// list, this fails for them, so that nobody takes an empty list as an item that was removed.
export const requirePlace = ({ contact_id, deal_id }: { contact_id?: string; deal_id?: string }, signal: AbortSignal) =>
  deal_id
    ? answer(api.GET("/api/deals/{id}", { params: { path: { id: deal_id } }, signal }))
    : answer(api.GET("/api/contacts/{id}", { params: { path: { id: contact_id ?? "" } }, signal }));
