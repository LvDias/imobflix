import { useInfiniteQuery, useQueryClient, type InfiniteData } from "@tanstack/react-query";
import { answer } from "@/features/customers/shared/api/answer";
import { joinPages, pages, type Page } from "@/features/customers/shared/api/pages";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type LeadForm = Schemas["LeadFormDto"];
export type ListedLeadForm = Schemas["ListedLeadFormDto"];
export type LeadFormBody = Schemas["CreateLeadFormBody"];
type LeadFormChange = Omit<Schemas["UpdateLeadFormBody"], "version">;

const leadFormsKey = ["customers", "lead-forms"];

export function useLeadForms() {
  return useInfiniteQuery({
    queryKey: leadFormsKey,
    ...pages,
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/lead-forms", {
        params: { query: { page: pageParam, per_page: 20 } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    select: joinPages<ListedLeadForm>,
  });
}

export function useLeadFormWrites() {
  const queryClient = useQueryClient();
  const refresh = () => queryClient.invalidateQueries({ queryKey: leadFormsKey });

  async function saved(request: Promise<LeadForm>) {
    try {
      const form = await request;
      await refresh();
      return form;
    } catch (error) {
      void refresh();
      throw error;
    }
  }

  return {
    refresh,
    create: (body: LeadFormBody) => saved(answer(api.POST("/api/lead-forms", { body }))),
    update: ({ id, version }: LeadForm, change: LeadFormChange) =>
      saved(answer(api.PATCH("/api/lead-forms/{id}", { params: { path: { id } }, body: { ...change, version } }))),
    replaceKey: ({ id, version }: LeadForm) =>
      saved(answer(api.PUT("/api/lead-forms/{id}/key", { params: { path: { id } }, body: { version } }))),
    async reload(id: string) {
      await queryClient.refetchQueries({ queryKey: leadFormsKey }, { throwOnError: true });
      const data = queryClient.getQueryData<InfiniteData<Page<ListedLeadForm>>>(leadFormsKey);
      return data && joinPages(data).rows.find((form) => form.id === id);
    },
  };
}
