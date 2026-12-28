import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useRef, useState } from "react";
import { answer } from "@/features/customers/shared/api/answer";
import { readSoon } from "@/components/shared/as-asked";
import { isStale } from "@/components/shared/failure-text";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { refusalOf } from "@/components/shared/use-refused-record";
import { rememberOwnParticipants } from "@/features/customers/shared/api/use-lost-participants";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type Deal = Schemas["DealDto"];
export type Missing = Schemas["MissingToCloseDto"];
export type Contact = Schemas["ContactDto"];
export type Parties = Schemas["DealPartyBody"][];
export type ContactChange = Omit<Schemas["UpdateContactBody"], "version">;

const dealKey = (id: string) => ["customers", "deal", id];
const contactKey = (id: string) => ["customers", "contact", id];
const closedBefore = ["customers", "closed-before"];

const readDeal = (id: string, signal?: AbortSignal) =>
  answer(api.GET("/api/deals/{id}", { params: { path: { id } }, signal }));
const readContact = (id: string, signal?: AbortSignal) =>
  answer(api.GET("/api/contacts/{id}", { params: { path: { id } }, signal }));

function useSinceOpening<Data>(queryKey: string[], read: (signal: AbortSignal) => Promise<Data>, enabled = true) {
  const [openedAt] = useState(() => Date.now());
  const { data, dataUpdatedAt, error, isError, isFetching, isPaused, isPending, refetch } = useQuery({
    ...keptForReturn,
    queryKey,
    queryFn: ({ signal }) => read(signal),
    refetchOnMount: "always",
    enabled,
  });
  // What the API refuses now is not shown from an earlier reading.
  const isCurrent = dataUpdatedAt >= openedAt && !refusalOf(error);
  return { data: isCurrent ? data : undefined, dataUpdatedAt, error, isError, isFetching, isPaused, isPending, refetch };
}

export const useDealToEnd = (id: string, enabled?: boolean) =>
  useSinceOpening(dealKey(id), (signal) => readDeal(id, signal), enabled);
export const useBuyer = (id: string) => useSinceOpening(contactKey(id), (signal) => readContact(id, signal));

export async function findByDocument(document: string) {
  const [contact] = await answer(api.POST("/api/contacts/searches", { body: { document, per_page: 1 } }));
  return contact;
}

async function closeDeal(id: string, body: Schemas["CloseDealBody"]): Promise<{ missing?: Missing }> {
  const { data, error, response } = await api.POST("/api/deals/{id}/close", { params: { path: { id } }, body });
  if (data) return {};
  if (error && "missing" in error.error && error.error.missing) return { missing: error.error.missing };
  throw new ApiError(response, error);
}

const hasFee = (deal: Deal, fee: Schemas["CloseDealBody"]["fee"]) =>
  fee && "percentage" in fee
    ? Number(deal.fee?.percentage) === Number(fee.percentage)
    : deal.fee?.amount_cents === fee?.amount_cents;

const leaves = (body: Schemas["LoseDealBody"] | Schemas["CloseDealBody"]) =>
  Boolean(body.confirms_customer_leaves || body.confirms_deal_leaves || body.confirms_property_leaves);

export function useClosingWrites(dealId: string) {
  const queryClient = useQueryClient();
  const queryKey = dealKey(dealId);
  const path = { id: dealId };
  const wasLost = useRef(false);

  // When the answer was lost, the deal says whether it is as asked. It never says by whom.
  // A conflict right after a lost answer may come from that same request.
  async function orAsAsked<Result>(
    request: Promise<Result>,
    isAsAsked: (deal: Deal) => boolean,
    takesData = false,
  ): Promise<Result | Deal> {
    try {
      return await request;
    } catch (error) {
      if (!(error instanceof Error)) throw error;
      const isLost = isUnconfirmed(error);
      if (!isLost && !(wasLost.current && isStale(error))) throw error;
      wasLost.current ||= isLost;
      // Out of the cache: the open form decides by itself when it takes another version.
      const now = await readSoon((signal) => readDeal(dealId, signal)).catch((unread: unknown) => {
        // Data was to leave with the ending: a deal that is gone is said as when the API answers that to the ending.
        throw takesData && unread instanceof ApiError && unread.status === 404 ? unread : error;
      });
      if (isAsAsked(now)) return now;
      throw error;
    }
  }

  // With `hasLeft` the deal is not of the agency any more: its page closes, and does not read it again.
  async function refresh(hasLeft = false) {
    const awaited = ["board", "deals", "deal"];
    void queryClient.invalidateQueries({
      queryKey: ["customers"],
      predicate: ({ queryKey: [, area] }) => area !== "contact" && !awaited.includes(String(area)),
    });
    await Promise.all(
      awaited.map((area) =>
        queryClient.invalidateQueries({
          queryKey: ["customers", area],
          refetchType: hasLeft && area === "deal" ? "none" : "active",
        }),
      ),
    );
  }

  return {
    refresh,
    async close(body: Schemas["CloseDealBody"]): Promise<{ missing?: Missing }> {
      const answer = await orAsAsked(
        closeDeal(dealId, body),
        (now) =>
          now.closed_on === body.closed_on &&
          // A rental is asked only for the day.
          (now.funnel === "rent" ||
            (now.value_cents === body.sale_value_cents &&
              now.property_title === body.property_title &&
              hasFee(now, body.fee))),
        leaves(body),
      );
      // A closed deal lacks nothing.
      if ("id" in answer || !answer.missing) queryClient.removeQueries({ queryKey: [...closedBefore, dealId] });
      return "id" in answer ? {} : answer;
    },
    lose: (body: Schemas["LoseDealBody"]) =>
      orAsAsked(
        answer(api.POST("/api/deals/{id}/lose", { params: { path }, body })),
        ({ loss_reason }) => loss_reason === body.reason,
        leaves(body),
      ),
    // The API forgets the day of the closing that is undone: it stays here, for who closes again in the same visit.
    async reopen(body: Schemas["ReopenDealBody"], closedOn?: string | null) {
      const deal = await orAsAsked(
        answer(api.POST("/api/deals/{id}/reopen", { params: { path }, body })),
        (now) => !now.closed_on && !now.loss_reason && now.stage_id === body.stage_id,
      );
      queryClient.setQueryDefaults(closedBefore, keptForReturn);
      if (closedOn) queryClient.setQueryData([...closedBefore, dealId], closedOn);
      return deal;
    },
    closedBefore: () => queryClient.getQueryData<string>([...closedBefore, dealId]),
    async changeParties(version: number, parties: Parties) {
      const deal = await answer(api.PATCH("/api/deals/{id}", { params: { path }, body: { version, parties } }));
      rememberOwnParticipants(dealId);
      return deal;
    },
    reload: () => queryClient.fetchQuery({ queryKey, queryFn: ({ signal }) => readDeal(dealId, signal), staleTime: 0 }),
    missing: () => queryClient.getQueryData<Deal>(queryKey)?.missing,
    keepMissing: (missing: Missing) =>
      // It is no reading of the deal, so it does not count as one.
      queryClient.setQueryData<Deal>(queryKey, (deal) => deal && { ...deal, missing }, {
        updatedAt: queryClient.getQueryState(queryKey)?.dataUpdatedAt,
      }),
    async updateContact({ id, version }: Contact, change: ContactChange) {
      const body = { ...change, version };
      const saved = await answer(api.PATCH("/api/contacts/{id}", { params: { path: { id } }, body }));
      queryClient.setQueryData(contactKey(id), saved);
      await refresh();
    },
  };
}
