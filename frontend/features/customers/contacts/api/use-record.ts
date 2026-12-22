import { useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { followUpsKey } from "@/features/customers/shared/api/follow-ups-key";
import { joinPages, pages } from "@/features/customers/shared/api/pages";
import type { SaveActivity } from "@/features/customers/shared/components/activity-sheet";
import type { UploadDocument } from "@/features/customers/shared/components/document-upload";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";

type Schemas = components["schemas"];

export type ContactFile = Schemas["ContactDocumentDto"];
export type Deal = Schemas["DealCardDto"];

const dealsPerPage = 10;

async function settle(request: Promise<{ response: Response; error?: Schemas["ErrorBody"] }>) {
  const { response, error } = await request;
  if (!response.ok) throw new ApiError(response, error);
}

export function useContactFollowUps(contactId: string) {
  return useInfiniteQuery({
    queryKey: [...followUpsKey, "contact", contactId],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/follow-ups", {
        params: { query: { contact_id: contactId, page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: joinPages,
  });
}

export function useContactDeals(contactId: string) {
  return useInfiniteQuery({
    queryKey: ["customers", "contact-deals", contactId],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/deals", {
        params: { query: { contact_id: contactId, page: pageParam, per_page: dealsPerPage } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: joinPages,
  });
}

export function useRoleInDeal(dealId: string, contactId: string) {
  return useQuery({
    queryKey: ["customers", "role-in-deal", dealId, contactId],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/deals/{id}", { params: { path: { id: dealId } }, signal });
      if (!data) throw new ApiError(response, error);
      return data.data.parties.find(({ contact_id }) => contact_id === contactId)?.role ?? null;
    },
  });
}

export function useContactTimeline(contactId: string) {
  const queryClient = useQueryClient();
  const queryKey = ["customers", "timeline", "contact", contactId];
  const query = useInfiniteQuery({
    queryKey,
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/contacts/{id}/timeline", {
        params: { path: { id: contactId }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: joinPages,
  });

  async function write(request: Parameters<typeof settle>[0]) {
    await settle(request);
    void queryClient.invalidateQueries({
      queryKey: ["customers"],
      predicate: ({ queryKey: [, area] }) => area !== "timeline",
    });
    await queryClient.invalidateQueries({ queryKey });
  }

  return {
    query,
    register: (body: Parameters<SaveActivity>[0]) =>
      write(api.POST("/api/activities", { body: { ...body, contact_id: contactId } })),
    update: (id: string, body: Parameters<SaveActivity>[0]) =>
      write(api.PUT("/api/activities/{id}", { params: { path: { id } }, body })),
    remove: (id: string) => write(api.DELETE("/api/activities/{id}", { params: { path: { id } } })),
  };
}

export function useContactFiles(contactId: string) {
  const queryClient = useQueryClient();
  const queryKey = ["customers", "files", "contact", contactId];
  const query = useQuery({
    queryKey,
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/contact-documents", {
        params: { query: { contact_id: contactId } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
  const reload = () => queryClient.invalidateQueries({ queryKey: ["customers", "files"] });

  const upload: UploadDocument = async ({ file, kind }, { onProgress, signal }) => {
    try {
      await settle(
        api.POST("/api/contact-documents", {
          params: {
            query: { kind, contact_id: contactId },
            header: { "X-File-Name": encodeURIComponent(file.name) },
          },
          body: "",
          bodySerializer: () => file,
          headers: { "Content-Type": "application/octet-stream" },
          fetch: sendWithProgress(onProgress),
          signal,
        }),
      );
    } finally {
      await reload();
    }
  };

  return {
    query,
    upload,
    reload,
    async remove(id: string) {
      await settle(api.DELETE("/api/contact-documents/{id}", { params: { path: { id } } }));
      await reload();
    },
  };
}

export async function fileAddress(id: string) {
  const { data, error, response } = await api.POST("/api/contact-documents/{id}/reveals", { params: { path: { id } } });
  if (!data) throw new ApiError(response, error);
  return data.data.url;
}
