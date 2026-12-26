import { useQuery, useQueryClient } from "@tanstack/react-query";
import { doneOrThrow } from "@/components/shared/lost-write";
import { thenReread, whileOnline } from "@/components/shared/read-again";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { isInAgency, useCurrentUser } from "@/lib/session";
import { useCanManagePrivacy, useCanSeeDocuments } from "./use-privacy-access";
import { answer } from "./answer";
import { useAllMembers, useCurrentMember } from "./use-members";

type Schemas = components["schemas"];

export type Origin = Schemas["ContactOriginDto"];
export type DataBlock = Schemas["DataBlockDto"];
export type OwnershipReview = Schemas["OwnershipReviewDto"];
type Contact = Schemas["ContactDto"];
export type Member = Schemas["MemberDto"];

export const reviewsPerPage = 20;
const reviewsKey = ["customers", "ownership-reviews"];
const contactKey = (id: string) => ["customers", "contact", id];

export function useIsInAgency() {
  const { data: user } = useCurrentUser();
  return Boolean(user && isInAgency(user));
}

export function useReadsInAgency() {
  const { data: user } = useCurrentUser();
  return useIsInAgency() && Boolean(user?.workspace?.permissions.includes("customer:read"));
}

export const seesEverything = ({ role }: Member) => role === "owner" || role === "admin";

// Who stops seeing a customer when the person in charge changes from `before` to `after`.
export function whoLosesAccess(
  { owner_id, before, after }: { owner_id?: string | null; before?: string | null; after?: string | null },
  members: Member[],
) {
  if (!before || before === after || before === owner_id) return undefined;
  return members.find((member) => member.id === before && !seesEverything(member));
}

export function whoGainsAccess({ owner_id, after }: { owner_id?: string | null; after: string }, members: Member[]) {
  if (after === owner_id) return undefined;
  return members.find((member) => member.id === after && !seesEverything(member));
}

// Owner and admin merge any two customers; a broker, only the ones they brought.
export function useCanMerge(origin: Origin | null | undefined) {
  const canManage = useCanManagePrivacy();
  const canSeeDocuments = useCanSeeDocuments();
  const { data: user } = useCurrentUser();
  const reader = useCurrentMember(!canManage && Boolean(origin?.owner_id));
  if (canManage) return true;
  const canWrite = user?.workspace?.permissions.includes("customer:write");
  return Boolean(origin?.owner_id && origin.owner_id === reader.id && canWrite && canSeeDocuments);
}

export function useMemberName() {
  const { data } = useAllMembers();
  return (id: string) => {
    if (!data) return undefined;
    const member = data.find((member) => member.id === id);
    if (!member) return "Pessoa que saiu da conta";
    return member.is_current_user ? `${member.name} (você)` : member.name;
  };
}

// `ownerId`: only what this person marked.
export function useOwnershipReviews(page: number, enabled: boolean, ownerId?: string) {
  return useQuery({
    queryKey: [...reviewsKey, page, ownerId],
    enabled,
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/contacts/ownership-reviews", {
        params: { query: { page, per_page: reviewsPerPage, owner_id: ownerId } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
  });
}

export function useOwnershipWrites() {
  const queryClient = useQueryClient();

  async function readAgain(id: string) {
    void queryClient.invalidateQueries({
      queryKey: ["customers"],
      predicate: ({ queryKey }) => queryKey[1] !== "contact" || queryKey[2] !== id,
    });
    await whileOnline(queryClient.invalidateQueries({ queryKey: contactKey(id) }));
  }

  return {
    readAgain,
    async assign({ id, version }: Contact, assignee_id: string | null) {
      const path = { id };
      const saved = await answer(api.PUT("/api/contacts/{id}/assignee", { params: { path }, body: { version, assignee_id } }));
      await queryClient.cancelQueries({ queryKey: contactKey(id) });
      queryClient.setQueryData<Contact>(
        contactKey(id),
        (contact) =>
          contact?.origin
            ? { ...contact, version: saved.version, origin: { ...contact.origin, assignee_id } }
            : contact,
      );
      void readAgain(id);
    },
    async restore({ id, version }: Contact, block: DataBlock) {
      const params = { path: { id } };
      // The value also leaves this list by itself after its term, and then the version stays.
      const isBack = async (signal: AbortSignal) => {
        const now = await answer(api.GET("/api/contacts/{id}", { params, signal }));
        return now.version !== version && now.origin && !now.origin.changed_by_others.some((change) => change.block === block);
      };
      const request = answer(api.POST("/api/contacts/{id}/restore-data", { params, body: { version, block } }));
      await thenReread(doneOrThrow(request, isBack), () => readAgain(id));
    },
    async review({ contact_id, is_repeated }: OwnershipReview) {
      const { error, response } = await api
        .POST("/api/contacts/{id}/ownership-review", { params: { path: { id: contact_id } }, body: { is_repeated } })
        .catch((failure: unknown) => {
          void queryClient.invalidateQueries({ queryKey: reviewsKey });
          throw failure;
        });
      // It may have been done, with the answer lost.
      if (response.status >= 500) void queryClient.invalidateQueries({ queryKey: reviewsKey });
      if (!response.ok && response.status !== 404) throw new ApiError(response, error);
      queryClient.setQueriesData<{ data: OwnershipReview[]; meta: Schemas["PageMeta"] }>(
        { queryKey: reviewsKey },
        (list) => list && { ...list, data: list.data.filter((row) => row.contact_id !== contact_id) },
      );
      void queryClient.invalidateQueries({ queryKey: reviewsKey });
      return response.ok;
    },
  };
}

// The CPF or CNPJ of a customer that a broker brought is only for that broker, the owner and admins to write.
export function useDocumentLock(origin: Origin | null | undefined) {
  const enabled = !useCanManagePrivacy() && Boolean(origin?.owner_id);
  const { ofSomeoneElse, isPending } = useBroughtBySomeoneElse(origin?.owner_id, enabled);
  return { isLocked: enabled && ofSomeoneElse, isPending: enabled && isPending };
}

// Unknown while the members load, and false if they fail: the API decides again.
export function useBroughtBySomeoneElse(brokerId: string | null | undefined, enabled: boolean) {
  const reader = useCurrentMember(enabled && Boolean(brokerId));
  return {
    ofSomeoneElse: Boolean(brokerId && reader.id && brokerId !== reader.id),
    isPending: Boolean(brokerId) && reader.isPending,
  };
}
