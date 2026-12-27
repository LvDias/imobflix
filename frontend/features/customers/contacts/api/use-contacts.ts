import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { useAsAsked } from "@/components/shared/as-asked";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { readAgain } from "@/components/shared/read-again";
import { api, ApiError } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

type Schemas = components["schemas"];
type ListQuery = NonNullable<operations["listContacts"]["parameters"]["query"]>;
type Answer<Data> = { data?: { data: Data }; error?: Schemas["ErrorBody"]; response: Response };

export type Contact = Schemas["ContactDto"];
export type ContactSummary = Schemas["ContactSummaryDto"];
export type NewContact = Schemas["RegisterContactBody"];
export type ContactChange = Omit<Schemas["UpdateContactBody"], "version">;
export type IdentityQuery = { document: string } | { document_or_whatsapp: string };
export type ContactFilters = Pick<ListQuery, "text" | "profile" | "label_id" | "source" | "arrival" | "referrals">;

export const contactsPerPage = 20;
const contactsKey = ["customers", "contacts"];
export const contactKey = (id: string) => ["customers", "contact", id];

async function answer<Data>(request: Promise<Answer<Data>>) {
  const { data, error, response } = await request;
  if (!data) throw new ApiError(response, error);
  return data.data;
}

export function useContacts({
  filters,
  identity,
  page,
  keepInMemory,
  enabled,
}: {
  filters: ContactFilters;
  identity: IdentityQuery | undefined;
  page: number;
  keepInMemory: boolean;
  enabled: boolean;
}) {
  return useQuery({
    queryKey: [...contactsKey, identity ?? filters, page],
    queryFn: async ({ signal }) => {
      const range = { page, per_page: contactsPerPage };
      const list = (query: ListQuery) => api.GET("/api/contacts", { params: { query: { ...query, ...range } }, signal });
      let answered = identity
        ? await api.POST("/api/contacts/searches", { body: { ...identity, ...range }, signal })
        : await list(filters);
      // An address kept from when the referrals were on shows the list without this filter.
      if (answered.error?.error.field === "referrals") answered = await list({ ...filters, referrals: undefined });
      const { data, error, response } = answered;
      if (!data) throw new ApiError(response, error);
      return data;
    },
    placeholderData: keepPreviousData,
    gcTime: keepInMemory ? undefined : 0,
    enabled,
  });
}

export function useContact(id: string) {
  return useQuery({
    ...keptForReturn,
    queryKey: contactKey(id),
    queryFn: ({ signal }) => readContact(id, signal),
  });
}

export async function findByDocument(document: string) {
  const [contact] = await answer(api.POST("/api/contacts/searches", { body: { document, per_page: 1 } }));
  return contact;
}

export function revealField(id: string, field: Schemas["RevealableFieldDto"]) {
  return async () => {
    const { value } = await answer(
      api.POST("/api/contacts/{id}/reveals", { params: { path: { id } }, body: { field } }),
    );
    return value;
  };
}

const readContact = (id: string, signal?: AbortSignal) =>
  answer(api.GET("/api/contacts/{id}", { params: { path: { id } }, signal }));

export function useContactWrites() {
  const queryClient = useQueryClient();
  const orAsAsked = useAsAsked();

  async function keep(contact: Contact) {
    const queryKey = contactKey(contact.id);
    await queryClient.cancelQueries({ queryKey });
    queryClient.setQueryData(queryKey, contact);
    void queryClient.invalidateQueries({ queryKey: ["customers"] });
  }

  return {
    async create(body: NewContact) {
      const contact = await answer(api.POST("/api/contacts", { body })).catch((error: Error) => {
        // Whoever goes to check must see who was saved.
        if (isUnconfirmed(error)) void queryClient.invalidateQueries({ queryKey: contactsKey });
        throw error;
      });
      await keep(contact);
      return contact;
    },
    async update(id: string, version: number, change: ContactChange) {
      const body = { ...change, version };
      const request = answer(api.PATCH("/api/contacts/{id}", { params: { path: { id } }, body }));
      await keep(await orAsAsked(request, change, (signal) => readContact(id, signal)));
    },
    async changeLabels(id: string, change: { add: string[]; remove: string[] }) {
      const queryKey = contactKey(id);
      try {
        const labels = await answer(api.PATCH("/api/contacts/{id}/labels", { params: { path: { id } }, body: change }));
        await queryClient.cancelQueries({ queryKey });
        queryClient.setQueryData<Contact>(queryKey, (contact) => contact && { ...contact, labels });
      } finally {
        void queryClient.invalidateQueries({ queryKey: ["customers"] });
      }
    },
    async remove(id: string) {
      // The lists are read again after a failure too: the record may be gone, or removed without an answer.
      try {
        await answer(api.DELETE("/api/contacts/{id}", { params: { path: { id } } }));
      } finally {
        void queryClient.invalidateQueries({ queryKey: contactKey(id), refetchType: "none" });
        void queryClient.invalidateQueries({
          queryKey: ["customers"],
          predicate: ({ queryKey }) => !queryKey.includes(id),
        });
      }
    },
    forget: (id: string) =>
      queryClient.removeQueries({
        queryKey: ["customers"],
        predicate: ({ queryKey }) => JSON.stringify(queryKey).includes(id),
      }),
    async reload(id: string) {
      const queryKey = contactKey(id);
      return readAgain<Contact>(queryClient, queryKey);
    },
  };
}
