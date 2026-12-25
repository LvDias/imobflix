import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { keptForReturn } from "@/components/shared/kept-for-return";

export type Member = components["schemas"]["MemberDto"];

const perPage = 100;

async function readPage(page: number, signal: AbortSignal) {
  const { data, error, response } = await api.GET("/api/members", {
    params: { query: { page, per_page: perPage } },
    signal,
  });
  if (!data) throw new ApiError(response, error);
  return data;
}

export function useCurrentMember(enabled = true) {
  const { data, isPending } = useAllMembers(enabled);
  return { id: data?.find(({ is_current_user }) => is_current_user)?.id, isPending };
}

export function useAllMembers(enabled = true) {
  return useQuery({
    ...keptForReturn,
    enabled,
    queryKey: ["customers", "members"],
    queryFn: async ({ signal }) => {
      const members: Member[] = [];
      for (let page = 1; ; page++) {
        const { data, meta } = await readPage(page, signal);
        members.push(...data);
        if (page * perPage >= meta.total) break;
      }
      return members.sort(
        (a, b) => Number(b.is_current_user) - Number(a.is_current_user) || a.name.localeCompare(b.name, "pt-BR"),
      );
    },
  });
}
