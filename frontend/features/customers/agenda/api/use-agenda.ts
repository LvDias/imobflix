import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { followUpsKey } from "@/features/customers/shared/api/follow-ups-key";

type FollowUpQuery = NonNullable<operations["listFollowUps"]["parameters"]["query"]>;
type Page<Row> = { data: Row[]; meta: components["schemas"]["PageMeta"] };
export type Birthday = components["schemas"]["BirthdayDto"];

const wholePage = 100;
const nextPage = 20;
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

const pages = {
  initialPageParam: 1,
  getNextPageParam: ({ meta }: Page<unknown>) => (meta.page * meta.per_page < meta.total ? meta.page + 1 : undefined),
};

function joinPages<Row extends { id: string }>({ pages }: { pages: Page<Row>[] }) {
  const rows = new Map(pages.flatMap(({ data }) => data).map((row) => [row.id, row]));
  return { rows: [...rows.values()], total: pages.at(-1)?.meta.total ?? 0 };
}

export function useFollowUpsUntilToday(assignee: string | undefined, enabled: boolean) {
  return useQuery({
    queryKey: [...followUpsKey, "until-today", assignee],
    queryFn: ({ signal }) =>
      readWhole((page) => readFollowUps({ when: "until_today", assignee, page, per_page: wholePage }, signal)),
    enabled,
  });
}

export function useNextFollowUps(assignee: string | undefined, enabled: boolean) {
  return useInfiniteQuery({
    queryKey: [...followUpsKey, "next", assignee],
    queryFn: ({ pageParam, signal }) =>
      readFollowUps({ when: "next", assignee, page: pageParam, per_page: nextPage }, signal),
    ...pages,
    select: joinPages,
    enabled,
  });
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

export function useStageNames() {
  return useQuery({
    queryKey: ["customers", "stages"],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/stages", { signal });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
    select: (stages) => new Map(stages.map(({ id, name }) => [id, name])),
  });
}

export function useHasNoContacts(enabled: boolean) {
  return useQuery({
    queryKey: ["customers", "has-no-contacts"],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/contacts", { params: { query: { per_page: 1 } }, signal });
      if (!data) throw new ApiError(response, error);
      return data.meta.total === 0;
    },
    enabled,
  });
}
