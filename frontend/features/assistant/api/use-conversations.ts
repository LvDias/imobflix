import { useInfiniteQuery, useMutation, useQuery, useQueryClient, type InfiniteData } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type Conversation = components["schemas"]["ConversationDto"];
export type Message = components["schemas"]["ConversationMessageDto"];

export const conversationsKey = ["assistant-conversations"];
export const conversationKey = (id: string | null) => ["assistant-conversation", id];

export function useConversations(enabled = true) {
  return useInfiniteQuery({
    enabled,
    queryKey: conversationsKey,
    initialPageParam: 1,
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/assistant/conversations", {
        params: { query: { page: pageParam, per_page: 20 } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    getNextPageParam: ({ meta }) => (meta.page * meta.per_page < meta.total ? meta.page + 1 : undefined),
    // A conversation used meanwhile moves to the top and pushes another one to the next page, which repeats it.
    select: ({ pages }) => [...new Map(pages.flatMap(({ data }) => data).map((one) => [one.id, one])).values()],
  });
}

export function useConversation(id: string | null) {
  return useQuery({
    queryKey: conversationKey(id),
    enabled: id !== null,
    // What was read is not kept: the person may lose the access to it before opening it again.
    gcTime: 0,
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/assistant/conversations/{id}", {
        params: { path: { id: id ?? "" } },
        signal,
      });
      if (response.status === 404) return null;
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

export function useEraseConversation() {
  const client = useQueryClient();
  return useMutation({
    networkMode: "always",
    mutationFn: async (id: string) => {
      const { error, response } = await api.DELETE("/api/assistant/conversations/{id}", { params: { path: { id } } });
      // Already erased, in another tab for example: what the person asked for is done.
      if (!response.ok && response.status !== 404) throw new ApiError(response, error);
    },
    // Leaves the list at once: reading it again may take long, or fail, and it is already erased.
    onSuccess: (_, id) =>
      client.setQueryData<InfiniteData<components["schemas"]["ConversationListResponse"]>>(
        conversationsKey,
        (list) =>
          list && {
            ...list,
            pages: list.pages.map((page) => ({ ...page, data: page.data.filter((one) => one.id !== id) })),
          },
      ),
    onSettled: () => void client.invalidateQueries({ queryKey: conversationsKey }),
  });
}
