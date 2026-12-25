import { keepPreviousData, useMutation, useQuery, useQueryClient, type QueryClient, type QueryKey } from "@tanstack/react-query";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { forgetRefusedData } from "@/components/shared/forget-refused-data";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { tellMemberIsGone } from "@/components/shared/member-is-gone";
import { refusalOf } from "@/components/shared/use-refused-record";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type Member = components["schemas"]["MemberDto"];
export type Invitation = components["schemas"]["InvitationDto"];

export const peoplePerPage = 20;

const peopleKey = ["workspace-people"];
export const isOfPeople = ([feature]: QueryKey) => feature === peopleKey[0];
export const dropPeopleLeftBehind = (queryClient: QueryClient) => dropLeftBehind(queryClient, peopleKey);

// The list on the screen, of the members or of the invitations: the pages left behind are of the watch.
export function forgetRefusedPeople(queryClient: QueryClient) {
  return queryClient.getQueryCache().subscribe((event) => {
    if (event.type !== "updated" || event.action.type !== "error" || !isOfPeople(event.query.queryKey)) return;
    if (refusalOf(event.action.error) === "forbidden") forgetRefusedData(event.query, event.action.error);
  });
}

export function useMembers(page: number) {
  return useQuery({
    queryKey: [...peopleKey, "members", page],
    ...keptForReturn,
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/members", {
        params: { query: { page, per_page: peoplePerPage } },
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    placeholderData: keepPreviousData,
  });
}

export function useInvitations(page: number) {
  return useQuery({
    queryKey: [...peopleKey, "invitations", page],
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/invitations", {
        params: { query: { page, per_page: peoplePerPage } },
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    placeholderData: keepPreviousData,
  });
}

export function useReloadPeople() {
  const client = useQueryClient();
  return () => void client.invalidateQueries({ queryKey: peopleKey });
}

// A refusal is also a 409, but reloading changes nothing: its message says why.
export const isStale = (error: unknown) =>
  error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused";

function usePeopleMutation<Variables, Data>(mutationFn: (variables: Variables) => Promise<Data>) {
  const reload = useReloadPeople();
  return useMutation({
    mutationFn,
    onSettled: (_data, error) => {
      if (!isStale(error)) reload();
    },
  });
}

export function useUpdateMember(id: string) {
  return usePeopleMutation(async (body: components["schemas"]["UpdateMemberBody"]) => {
    const { data, error, response } = await api.PATCH("/api/members/{id}", { params: { path: { id } }, body });
    if (!data) throw new ApiError(response, error);
  });
}

export function useRemoveMember(id: string) {
  return usePeopleMutation(async () => {
    try {
      const { data, error, response } = await api.DELETE("/api/members/{id}", { params: { path: { id } } });
      if (!data) throw new ApiError(response, error);
    } catch (error) {
      // Without an answer the member may be gone.
      if (!(error instanceof ApiError) || error.status === 404 || error.status >= 500) tellMemberIsGone();
      throw error;
    }
    tellMemberIsGone();
  });
}

export function useInvite() {
  return usePeopleMutation(async (body: components["schemas"]["CreateInvitationBody"]) => {
    const { data, error, response } = await api.POST("/api/invitations", { body });
    if (!data) throw new ApiError(response, error);
  });
}

export function useResendInvitation(id: string) {
  return usePeopleMutation(async () => {
    const { data, error, response } = await api.POST("/api/invitations/{id}/resend", { params: { path: { id } } });
    if (!data) throw new ApiError(response, error);
  });
}

export function useCancelInvitation(id: string) {
  return usePeopleMutation(async () => {
    const { data, error, response } = await api.DELETE("/api/invitations/{id}", { params: { path: { id } } });
    if (!data) throw new ApiError(response, error);
  });
}
