import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api, ApiError } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

type Schemas = components["schemas"];
type ListQuery = NonNullable<operations["listDeals"]["parameters"]["query"]>;
type BoardQuery = NonNullable<operations["getBoard"]["parameters"]["query"]>;

export type DealCard = Schemas["DealCardDto"];
export type DealFilters = BoardQuery;
export type DealSort = NonNullable<ListQuery["sort"]>;
export type NewDeal = Schemas["CreateDealBody"];
export type Column = Schemas["BoardColumnDto"] & { pages: number };

export const dealsPerPage = 20;
const cardsPerStage = 30;
const refreshEvery = 30_000;

const boardKey = (filters: DealFilters) => ["customers", "board", filters];

async function readDeals(query: ListQuery, signal?: AbortSignal) {
  const { data, error, response } = await api.GET("/api/deals", { params: { query }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

const readStagePage = (filters: DealFilters, stage_id: string, page: number, signal?: AbortSignal) =>
  readDeals({ ...filters, stage_id, sort: "board", per_page: cardsPerStage, page }, signal);

function withoutRepeats(columns: Column[]) {
  const seen = new Set<string>();
  return columns.map((column) => ({
    ...column,
    deals: column.deals.filter(({ id }) => !seen.has(id) && seen.add(id)),
  }));
}

export function useBoard(filters: DealFilters, { held }: { held: boolean }) {
  const queryClient = useQueryClient();
  const queryKey = boardKey(filters);
  return useQuery({
    queryKey,
    queryFn: async ({ signal }) => {
      const shown = queryClient.getQueryData<Column[]>(queryKey);
      const { data, error, response } = await api.GET("/api/deals/board", { params: { query: filters }, signal });
      if (!data) throw new ApiError(response, error);
      const columns = data.data.map(async (column) => {
        const wanted = shown?.find(({ stage }) => stage.id === column.stage.id)?.pages ?? 1;
        const pages = Math.min(wanted, Math.max(1, Math.ceil(column.total / cardsPerStage)));
        const more = await Promise.all(
          Array.from({ length: pages - 1 }, (_, index) => readStagePage(filters, column.stage.id, index + 2, signal)),
        );
        return { ...column, pages, deals: [...column.deals, ...more.flatMap((page) => page.data)] };
      });
      return withoutRepeats(await Promise.all(columns));
    },
    placeholderData: keepPreviousData,
    refetchInterval: held ? false : refreshEvery,
    refetchOnWindowFocus: !held,
  });
}

export function useBoardCache(filters: DealFilters) {
  const queryClient = useQueryClient();
  const queryKey = boardKey(filters);

  const change = (update: (columns: Column[]) => Column[]) =>
    queryClient.setQueryData<Column[]>(queryKey, (columns) => columns && update(columns), {
      updatedAt: queryClient.getQueryState(queryKey)?.dataUpdatedAt,
    });

  return {
    change,
    read: () => queryClient.getQueryData<Column[]>(queryKey),
    pause: () => queryClient.cancelQueries({ queryKey }),
    async loadMore({ stage, pages }: Column) {
      const { data, meta } = await readStagePage(filters, stage.id, pages + 1);
      await queryClient.cancelQueries({ queryKey });
      change((columns) =>
        withoutRepeats(
          columns.map((column) =>
            column.stage.id === stage.id
              ? { ...column, pages: pages + 1, total: meta.total, deals: [...column.deals, ...data] }
              : column,
          ),
        ),
      );
    },
  };
}

export function useDealList(
  filters: DealFilters,
  { stage_id, sort, page }: { stage_id?: string; sort: DealSort; page: number },
) {
  return useQuery({
    queryKey: ["customers", "deals", filters, stage_id, sort, page],
    queryFn: ({ signal }) => readDeals({ ...filters, stage_id, sort, page, per_page: dealsPerPage }, signal),
    placeholderData: keepPreviousData,
  });
}

export function useContactName(id: string | null) {
  return useQuery({
    ...keptForReturn,
    queryKey: ["customers", "contact", id],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/contacts/{id}", {
        params: { path: { id: String(id) } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
    enabled: id !== null,
  });
}

export async function readDeal(id: string, signal: AbortSignal) {
  const { data, error, response } = await api.GET("/api/deals/{id}", { params: { path: { id } }, signal });
  if (!data) throw new ApiError(response, error);
  return data.data;
}

export async function createDeal(body: NewDeal) {
  const { data, error, response } = await api.POST("/api/deals", { body });
  if (!data) throw new ApiError(response, error);
  return data.data;
}

export function useRefreshDeals() {
  const queryClient = useQueryClient();
  return async () => {
    await Promise.all(
      // The first deal may come with the first customer: the next one starts from the search.
      ["board", "deals", "has-no-contacts", "has-no-deals"].map((name) => queryClient.invalidateQueries({ queryKey: ["customers", name] })),
    );
  };
}
