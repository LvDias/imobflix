import { useMutation, useQueryClient } from "@tanstack/react-query";
import { answer } from "@/features/customers/shared/api/answer";
import { stagesKey, type Stage } from "@/features/customers/shared/api/use-stages";
import { api } from "@/lib/api/client";
import { isFixed } from "../schemas/stage";
import { useRefresh } from "./use-refresh";

export function useStageWrites() {
  const queryClient = useQueryClient();
  const refresh = useRefresh(stagesKey);
  const read = () => queryClient.getQueryData<Stage[]>(stagesKey) ?? [];

  const shared = {
    mutationKey: stagesKey,
    scope: { id: stagesKey.join() },
    networkMode: "always" as const,
    onSettled: () => (queryClient.isMutating({ mutationKey: stagesKey }) > 1 ? undefined : refresh()),
  };

  const move = useMutation({
    ...shared,
    mutationFn: async ({ id }: { id: string; by: 1 | -1 }) => {
      const stages = read();
      const stage_ids = stages.filter((stage) => !isFixed(stage)).map((stage) => stage.id);
      await answer(api.PUT("/api/stages/order", { body: { stage_ids } }));
      return { position: stages.findIndex((stage) => stage.id === id) + 1, total: stages.length };
    },
    onMutate: async ({ id, by }) => {
      await queryClient.cancelQueries({ queryKey: stagesKey });
      const before = read();
      const index = before.findIndex((stage) => stage.id === id);
      const target = before[index + by];
      if (index < 0 || !target || isFixed(target)) return { before };
      queryClient.setQueryData(stagesKey, before.with(index, target).with(index + by, before[index]));
      return { before };
    },
    onError: (_error, _move, context) => {
      if (context) queryClient.setQueryData(stagesKey, context.before);
    },
  });

  const add = useMutation({
    ...shared,
    mutationFn: (name: string) => answer(api.POST("/api/stages", { body: { name } })),
  });

  const rename = useMutation({
    ...shared,
    mutationFn: ({ id, name }: { id: string; name: string }) =>
      answer(api.PATCH("/api/stages/{id}", { params: { path: { id } }, body: { name } })),
  });

  const remove = useMutation({
    ...shared,
    mutationFn: (id: string) => answer(api.DELETE("/api/stages/{id}", { params: { path: { id } } })),
  });

  return { move: move.mutateAsync, add: add.mutateAsync, rename: rename.mutateAsync, remove: remove.mutateAsync };
}
