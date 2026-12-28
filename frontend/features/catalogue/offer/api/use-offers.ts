import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import type { DeskRow } from "@/components/shared/listing-copy/holds";
import { api, ApiError } from "@/lib/api/client";
import { deskKey } from "@/lib/catalogue-keys";

export const maxOffers = 200;
// The addresses of the photos last 10 minutes.
const photosLast = 8 * 60_000;

type Filters = { is_offered: boolean; only_ready?: boolean; search?: string };

async function readDesk(query: Filters & { page: number; per_page: number }, signal?: AbortSignal) {
  const { data, error, response } = await api.GET("/api/catalogue/desk", { params: { query }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

export const useDesk = (filters: Filters) =>
  useInfiniteQuery({
    queryKey: [...deskKey, "list", filters],
    queryFn: ({ pageParam, signal }) => readDesk({ ...filters, page: pageParam, per_page: 20 }, signal),
    initialPageParam: 1,
    getNextPageParam: ({ meta }) => (meta.page * meta.per_page < meta.total ? meta.page + 1 : undefined),
    refetchInterval: photosLast,
  });

// All of them, and not only the ones of the first page: one button confirms every offer to everybody.
async function readRestored(signal?: AbortSignal) {
  const rows: DeskRow[] = [];
  for (let page = 1; ; page++) {
    const { data, meta } = await readDesk({ is_offered: true, page, per_page: 100 }, signal);
    rows.push(...data.filter(({ restored_from }) => restored_from));
    if (page * meta.per_page >= meta.total) return rows;
  }
}

export const useRestored = () =>
  useQuery({
    queryKey: [...deskKey, "restored"],
    queryFn: ({ signal }) => readRestored(signal),
    refetchInterval: photosLast,
  });

// The list, and not the draft, whose reading is written in the audit. Null: it is not in the catalogue.
// By the version too: a price or a status changed in the same page changes it.
export const useOfferOf = ({ code, id, version }: { code: string; id: string; version: number }, enabled: boolean) =>
  useQuery({
    queryKey: [...deskKey, "of", id, version],
    queryFn: async ({ signal }) => {
      const { data } = await readDesk({ is_offered: true, search: code, page: 1, per_page: 20 }, signal);
      return data.find(({ property_id }) => property_id === id) ?? null;
    },
    enabled,
  });
