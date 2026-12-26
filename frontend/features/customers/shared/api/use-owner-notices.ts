import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { useReadsInAgency } from "./use-ownership";

type Schemas = components["schemas"];

export type OwnerNotice = Schemas["OwnerNoticeDto"];
type NoticeList = Schemas["OwnerNoticeListResponse"];

export const noticesPerPage = 20;
const listsKey = ["customers", "owner-notices", "list"];
const unseenKey = ["customers", "owner-notices", "unseen"];

async function read(query: { page?: number; per_page: number; unseen?: boolean }, signal: AbortSignal) {
  const { data, error, response } = await api.GET("/api/owner-notices", { params: { query }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

export function useOwnerNotices(page: number) {
  return useQuery({
    queryKey: [...listsKey, page],
    enabled: useReadsInAgency(),
    queryFn: ({ signal }) => read({ page, per_page: noticesPerPage }, signal),
  });
}

// For the number, and for the ones that ask for something.
// shortcut: these are looked for in the 100 newest; ask the API for them by kind if somebody has more to see.
export function useUnseenNotices() {
  return useQuery({
    queryKey: unseenKey,
    enabled: useReadsInAgency(),
    queryFn: ({ signal }) => read({ unseen: true, per_page: 100 }, signal),
  });
}

export function useMarkSeen() {
  const queryClient = useQueryClient();
  return useMutation({
    // Nobody pressed anything: it waits for the network, and goes by itself.
    networkMode: "online",
    mutationFn: async (ids: string[]) => {
      const { error, response } = await api.POST("/api/owner-notices/seen", { body: { ids } });
      if (!response.ok) throw new ApiError(response, error);
    },
    onSuccess: (_, ids) => {
      queryClient.setQueriesData<NoticeList>({ queryKey: listsKey }, (list) =>
        list && {
          ...list,
          data: list.data.map((notice) => (ids.includes(notice.id) ? { ...notice, is_seen: true } : notice)),
        },
      );
      void queryClient.invalidateQueries({ queryKey: unseenKey });
    },
  });
}
