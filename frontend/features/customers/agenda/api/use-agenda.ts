import { useInfiniteQuery, useQuery, useQueryClient, type InfiniteData } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { api, ApiError } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { followUpsKey } from "@/features/customers/shared/api/follow-ups-key";
import { joinPages, pages, readWhole, wholePage, type Page } from "@/features/customers/shared/api/pages";

type FollowUpQuery = NonNullable<operations["listFollowUps"]["parameters"]["query"]>;
export type Birthday = components["schemas"]["BirthdayDto"];

const pageSize = 20;
export const homeItems = 5;

async function readFollowUps(query: FollowUpQuery, signal: AbortSignal) {
  const { data, error, response } = await api.GET("/api/follow-ups", { params: { query }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

type Period = { from: string; to: string };

async function readBirthdays(page: number, signal: AbortSignal, period?: Period) {
  const { data, error, response } = await api.GET("/api/contacts/birthdays", {
    params: { query: { ...period, page, per_page: wholePage } },
    signal,
  });
  if (!data) throw new ApiError(response, error);
  return data;
}

function useFollowUpPages(when: "late" | "next", assignee: string | undefined, enabled: boolean) {
  const queryClient = useQueryClient();
  const queryKey = [...followUpsKey, when, assignee];
  const query = useInfiniteQuery({
    queryKey,
    queryFn: ({ pageParam, signal }) => readFollowUps({ when, assignee, page: pageParam, per_page: pageSize }, signal),
    ...pages,
    select: joinPages,
    enabled,
  });
  const [asked, setAsked] = useState<{ assignee: string | undefined; failedAt?: number }>();
  const listRef = useRef<object>(null);

  useEffect(() => {
    listRef.current = {};
    return () => {
      listRef.current = null;
    };
  }, [assignee]);

  const pagesRead = () => queryClient.getQueryData<InfiniteData<Page<unknown>>>(queryKey)?.pages ?? [];
  const hasMore = () => pagesRead().slice(-1).some((page) => pages.getNextPageParam(page) !== undefined);

  // A page is an offset: what was completed or postponed moves the rest up, so the
  // pages on screen are read again before the next one, or an item would be skipped.
  // A reading that starts meanwhile takes the place of this one: the click waits for it.
  async function fetchNextPage() {
    const [list, count, click] = [listRef.current, pagesRead().length, { assignee }];
    let current: Pick<typeof query, "isError" | "isRefetchError" | "isFetching" | "errorUpdatedAt"> = query;
    setAsked(click);
    do {
      const isOutdated = current.isRefetchError || current.isFetching;
      current = await (isOutdated ? query.refetch({ cancelRefetch: false }) : query.fetchNextPage());
    } while (listRef.current === list && !current.isError && hasMore() && pagesRead().length <= count);
    const failed = listRef.current === list && current.isRefetchError;
    setAsked((last) => (last !== click ? last : failed ? { assignee, failedAt: current.errorUpdatedAt } : undefined));
    return current;
  }

  const here = asked?.assignee === assignee ? asked : undefined;
  const isWaiting = here !== undefined && here.failedAt === undefined;
  const failedAgain = query.isRefetchError && here?.failedAt === query.errorUpdatedAt;
  return {
    ...query,
    fetchNextPage,
    isFetchingNextPage: query.isFetchingNextPage || isWaiting,
    isFetchNextPageError: query.isFetchNextPageError || failedAgain,
  };
}

export function useLateFollowUps(assignee: string | undefined, enabled: boolean) {
  return useFollowUpPages("late", assignee, enabled);
}

export function useTodayFollowUps(assignee: string | undefined, enabled: boolean) {
  return useQuery({
    queryKey: [...followUpsKey, "today", assignee],
    queryFn: ({ signal }) =>
      readWhole((page) => readFollowUps({ when: "today", assignee, page, per_page: wholePage }, signal)),
    enabled,
  });
}

// The completed ones too.
export function useFollowUpsOfPeriod(period: Period, assignee: string | undefined) {
  return useQuery({
    queryKey: [...followUpsKey, "period", period, assignee],
    queryFn: ({ signal }) => readWhole((page) => readFollowUps({ ...period, assignee, page, per_page: wholePage }, signal)),
  });
}

export function useNextFollowUps(assignee: string | undefined, enabled: boolean) {
  return useFollowUpPages("next", assignee, enabled);
}

export function useFollowUpsForHome() {
  return useQuery({
    queryKey: [...followUpsKey, "home"],
    // Whole: the oldest come first, so the ones of today are at the end.
    queryFn: ({ signal }) =>
      readWhole((page) => readFollowUps({ when: "until_today", assignee: "me", page, per_page: wholePage }, signal)),
  });
}

// Null without any. The next one, when none is late or of today.
export function useFirstFollowUp(enabled: boolean) {
  return useQuery({
    queryKey: [...followUpsKey, "first"],
    queryFn: async ({ signal }) => (await readFollowUps({ assignee: "me", per_page: 1 }, signal)).data[0] ?? null,
    enabled,
  });
}

export function useUnassignedCount(enabled: boolean) {
  return useQuery({
    queryKey: [...followUpsKey, "unassigned-count"],
    queryFn: async ({ signal }) => (await readFollowUps({ assignee: "nobody", per_page: 1 }, signal)).meta.total,
    enabled,
  });
}

// Without a period, the next 30 days.
export function useBirthdays(enabled = true, period?: Period) {
  return useQuery({
    queryKey: ["customers", "birthdays", period],
    queryFn: ({ signal }) => readWhole((page) => readBirthdays(page, signal, period)),
    enabled,
  });
}

type DealQuery = NonNullable<operations["listDeals"]["parameters"]["query"]>;

function useDealsForHome(name: string, query: DealQuery, enabled = true) {
  return useInfiniteQuery({
    queryKey: ["customers", name],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/deals", {
        params: { query: { ...query, page: pageParam, per_page: homeItems } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: joinPages,
    enabled,
  });
}

export function useOpenProposals(enabled: boolean) {
  return useInfiniteQuery({
    queryKey: ["customers", "open-proposals"],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/proposals/open", {
        params: { query: { page: pageParam, per_page: homeItems } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: joinPages,
    enabled,
  });
}

export const useStoppedDeals = () => useDealsForHome("stopped-deals", { stopped: true, sort: "longest_stopped" });

export const useNewLeads = (enabled: boolean) =>
  useDealsForHome("new-leads", { new_leads: true, sort: "longest_waiting" }, enabled);
