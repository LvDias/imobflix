import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { answer } from "@/features/customers/shared/api/answer";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type ChecklistItem = Schemas["ChecklistItemDto"];
type Change = { id: string } & ({ done: boolean } | { text: string; seen: ChecklistItem } | { by: 1 | -1 });

const replace = (items: ChecklistItem[], id: string, change: Partial<ChecklistItem>) =>
  items.map((item) => (item.id === id ? { ...item, ...change } : item));

export function useChecklist(dealId: string) {
  const queryClient = useQueryClient();
  const queryKey = ["customers", "checklist", dealId];
  const query = useQuery({
    ...keptForReturn,
    queryKey,
    queryFn: ({ signal }) =>
      answer(api.GET("/api/deals/{id}/checklist", { params: { path: { id: dealId } }, signal })),
  });
  const read = () => queryClient.getQueryData<ChecklistItem[]>(queryKey) ?? [];

  // False when there is no list to tell it.
  const isGone = (id: string) =>
    queryClient.getQueryData<ChecklistItem[]>(queryKey)?.every((item) => item.id !== id) ?? false;

  // As the list has it now.
  const itemNow = (id: string) => read().find((item) => item.id === id);

  async function write(update: (items: ChecklistItem[]) => ChecklistItem[]) {
    await queryClient.cancelQueries({ queryKey });
    queryClient.setQueryData<ChecklistItem[]>(queryKey, (items) => items && update(items));
  }

  const shared = {
    mutationKey: queryKey,
    scope: { id: queryKey.join() },
    networkMode: "always" as const,
    onSettled: () => {
      if (queryClient.isMutating({ mutationKey: queryKey }) > 1) return;
      void queryClient.invalidateQueries({ queryKey: ["customers", "board"] });
      void queryClient.invalidateQueries({ queryKey: ["customers", "deals"] });
      return queryClient.invalidateQueries({ queryKey });
    },
  };

  const change = useMutation({
    ...shared,
    mutationFn: async ({ id, ...change }: Change) => {
      const items = read();
      const index = items.findIndex((item) => item.id === id);
      const current = items[index];
      const isStale = "seen" in change && change.seen.text !== current?.text;
      const version = (isStale ? change.seen.version : current?.version) ?? 0;
      const body =
        "by" in change ? { position: index + 1 + change.by } : "seen" in change ? { text: change.text } : change;
      const saved = await answer(
        api.PATCH("/api/deals/{id}/checklist/{item_id}", {
          params: { path: { id: dealId, item_id: id } },
          body: { ...body, version },
        }),
      );
      await write((items) => {
        if (!("by" in change)) return replace(items, id, { version: saved.version, text: saved.text });
        const others = items.filter((item) => item.id !== id);
        others.splice(index + change.by, 0, saved);
        return others;
      });
      return { position: read().findIndex((item) => item.id === id) + 1, total: read().length };
    },
    onMutate: async (change) => {
      if ("done" in change) await write((items) => replace(items, change.id, { done: change.done }));
    },
    onError: async (_error, change) => {
      if ("done" in change) await write((items) => replace(items, change.id, { done: !change.done }));
    },
  });

  const add = useMutation({
    ...shared,
    mutationFn: async (body: Schemas["RegisterChecklistItemBody"]) => {
      const item = await answer(
        api.POST("/api/deals/{id}/checklist", { params: { path: { id: dealId } }, body }),
      );
      await write((items) => items.toSpliced((body.position ?? items.length + 1) - 1, 0, item));
    },
  });

  const remove = useMutation({
    ...shared,
    mutationFn: async (id: string) => {
      const position = read().findIndex((item) => item.id === id) + 1;
      const { text, done } = await answer(
        api.DELETE("/api/deals/{id}/checklist/{item_id}", { params: { path: { id: dealId, item_id: id } } }),
      );
      await write((items) => items.filter((item) => item.id !== id));
      return { text, done, position };
    },
  });

  return { query, isGone, itemNow, change: change.mutateAsync, add: add.mutateAsync, remove: remove.mutateAsync };
}
