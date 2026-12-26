import { useQueryClient } from "@tanstack/react-query";
import { readAgain } from "@/components/shared/read-again";
import { answer } from "@/features/customers/shared/api/answer";
import { labelsKey } from "@/features/customers/shared/api/use-labels";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { useRefresh } from "./use-refresh";

type Schemas = components["schemas"];

export type Label = Schemas["LabelUsageDto"];

export function useLabelWrites() {
  const queryClient = useQueryClient();
  const refresh = useRefresh(labelsKey);
  return {
    refresh,
    async create(body: Schemas["RegisterLabelBody"]) {
      await answer(api.POST("/api/labels", { body }));
      await refresh();
    },
    async update(id: string, body: Schemas["UpdateLabelBody"]) {
      await answer(api.PATCH("/api/labels/{id}", { params: { path: { id } }, body }));
      await refresh();
    },
    async remove(id: string) {
      await answer(api.DELETE("/api/labels/{id}", { params: { path: { id } } }));
      await refresh();
    },
    async reload(id: string) {
      const labels = await readAgain<Label[]>(queryClient, labelsKey);
      return labels?.find((label) => label.id === id);
    },
  };
}
