import { useQueryClient } from "@tanstack/react-query";
import { removedOrGone } from "@/components/shared/lost-write";
import { readAgain, thenReread } from "@/components/shared/read-again";
import { answer } from "@/features/customers/shared/api/answer";
import { readTemplates, templateKey, templatesKey } from "@/features/customers/shared/api/use-contract-templates";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export function useTemplateWrites() {
  const queryClient = useQueryClient();
  const refresh = () => queryClient.invalidateQueries({ queryKey: templatesKey, exact: true });
  return {
    refresh,
    async create(body: Schemas["RegisterContractTemplateBody"]) {
      await answer(api.POST("/api/contract-templates", { body }));
      await refresh();
    },
    async update(id: string, body: Schemas["UpdateContractTemplateBody"]) {
      await answer(api.PUT("/api/contract-templates/{id}", { params: { path: { id } }, body }));
      await refresh();
    },
    remove: (id: string) =>
      thenReread(
        removedOrGone(answer(api.DELETE("/api/contract-templates/{id}", { params: { path: { id } } })), id, readTemplates),
        refresh,
      ),
    reload: (id: string) => readAgain(queryClient, templateKey(id)),
  };
}
