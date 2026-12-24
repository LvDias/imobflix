import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { followUpsKey } from "@/features/customers/shared/api/follow-ups-key";
import { joinPages, pages, type Page } from "@/features/customers/shared/api/pages";

type FollowUpQuery = NonNullable<operations["listFollowUps"]["parameters"]["query"]>;
export type Birthday = components["schemas"]["BirthdayDto"];

const wholePage = 100;
const pageSize = 20;
export const homeItems = 5;

async function readFollowUps(query: FollowUpQuery, signal: AbortSignal) {
  const { data, error, response } = await api.GET("/api/follow-ups", { params: { query }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

async function readBirthdays(page: number, signal: AbortSignal) {
  const { data, error, response } = await api.GET("/api/contacts/birthdays", {
    params: { query: { page, per_page: wholePage } },
    signal,
  });
  if (!data) throw new ApiError(response, error);
  return data;
}

async function readWhole<Row>(read: (page: number) => Promise<Page<Row>>) {
  const rows: Row[] = [];
  for (let page = 1; ; page++) {
    const { data, meta } = await read(page);
    rows.push(...data);
    if (page * wholePage >= meta.total) return rows;
  }
}

function useFollowUpPages(when: "late" | "next", assignee: string | undefined, enabled: boolean) {
  const query = useInfiniteQuery({
    queryKey: [...followUpsKey, when, assignee],
    queryFn: ({ pageParam, signal }) => readFollowUps({ when, assignee, page: pageParam, per_page: pageSize }, signal),
    ...pages,
    select: joinPages,
    enabled,
  });

  // A page is an offset: what was completed or postponed moves the rest up, so the
  // pages on screen are read again before the next one, or an item would be skipped.
  async function fetchNextPage() {
    if (query.isRefetchError || (query.isFetching && !query.isFetchingNextPage)) {
      const current = await query.refetch({ cancelRefetch: false });
      if (current.isError || current.isFetching) return current;
    }
    return query.fetchNextPage();
  }

  return { ...query, fetchNextPage };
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

export function useNextFollowUps(assignee: string | undefined, enabled: boolean) {
  return useFollowUpPages("next", assignee, enabled);
}

export function useFollowUpsForHome() {
  return useQuery({
    queryKey: [...followUpsKey, "home"],
    queryFn: ({ signal }) => readFollowUps({ when: "until_today", assignee: "me", per_page: homeItems }, signal),
  });
}

export function useUnassignedCount(enabled: boolean) {
  return useQuery({
    queryKey: [...followUpsKey, "unassigned-count"],
    queryFn: async ({ signal }) => (await readFollowUps({ assignee: "nobody", per_page: 1 }, signal)).meta.total,
    enabled,
  });
}

export function useBirthdays(enabled = true) {
  return useQuery({
    queryKey: ["customers", "birthdays"],
    queryFn: ({ signal }) => readWhole((page) => readBirthdays(page, signal)),
    enabled,
  });
}

export function useStoppedDeals() {
  return useInfiniteQuery({
    queryKey: ["customers", "stopped-deals"],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/deals", {
        params: { query: { stopped: true, sort: "longest_stopped", page: pageParam, per_page: homeItems } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: joinPages,
  });
}
