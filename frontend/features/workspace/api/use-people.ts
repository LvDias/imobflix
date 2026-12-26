import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { announceMemberRemoval, forgetMember } from "@/components/shared/area-watch";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { keptForReturn } from "@/lib/kept-for-return";

export type Member = components["schemas"]["MemberDto"];
export type Invitation = components["schemas"]["InvitationDto"];

export const peoplePerPage = 20;

const peopleKey = ["workspace-people"];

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
  const client = useQueryClient();
  return usePeopleMutation(async () => {
    const { data, error, response } = await api.DELETE("/api/members/{id}", { params: { path: { id } } });
    if (!data) throw new ApiError(response, error);
    forgetMember(client);
    announceMemberRemoval();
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
