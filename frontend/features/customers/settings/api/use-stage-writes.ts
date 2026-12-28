import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useRef } from "react";
import { removedOrGone } from "@/components/shared/lost-write";
import { answer } from "@/features/customers/shared/api/answer";
import type { SimpleStage } from "@/components/shared/simple-stage";
import { stagesKey, type Stage } from "@/features/customers/shared/api/use-stages";
import { api } from "@/lib/api/client";
import { isFixed } from "../schemas/stage";
import { useRefresh } from "./use-refresh";

export function useStageWrites() {
  const queryClient = useQueryClient();
  const refresh = useRefresh(stagesKey);
  const refusals = useRef(0);
  const read = () => queryClient.getQueryData<Stage[]>(stagesKey) ?? [];

  async function write(change: (stages: Stage[]) => Stage[]) {
    await queryClient.cancelQueries({ queryKey: stagesKey });
    queryClient.setQueryData<Stage[]>(stagesKey, (stages) => stages && change(stages));
  }

  const shared = {
    mutationKey: stagesKey,
    scope: { id: stagesKey.join() },
    networkMode: "always" as const,
    onSettled: () => (queryClient.isMutating({ mutationKey: stagesKey }) > 1 ? undefined : refresh()),
  };

  const move = useMutation({
    ...shared,
    mutationFn: async ({ id, refusalsSeen }: { id: string; by: 1 | -1; refusalsSeen: number }) => {
      if (refusalsSeen !== refusals.current) return undefined;
      const all = read();
      const funnel = all.find((stage) => stage.id === id)?.funnel;
      const stages = all.filter((stage) => stage.funnel === funnel);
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
      refusals.current += 1;
      if (context) queryClient.setQueryData(stagesKey, context.before);
    },
  });

  const add = useMutation({
    ...shared,
    mutationFn: async ({ name, funnel }: { name: string; funnel?: "rent" }) => {
      const stage = await answer(api.POST("/api/stages", { body: { name, funnel } }));
      await write((stages) => stages.toSpliced(stages.findLastIndex((last) => last.funnel === funnel) - 1, 0, stage));
      return stage;
    },
  });

  const rename = useMutation({
    ...shared,
    mutationFn: async ({ id, name }: { id: string; name: string }) => {
      const saved = await answer(api.PATCH("/api/stages/{id}", { params: { path: { id } }, body: { name } }));
      await write((stages) => stages.map((stage) => (stage.id === id ? saved : stage)));
    },
  });

  const setSimple = useMutation({
    ...shared,
    mutationFn: async ({ id, simple_stage }: { id: string; simple_stage: SimpleStage }) => {
      const saved = await answer(
        api.PATCH("/api/stages/{id}", { params: { path: { id } }, body: { simple_stage } }),
      );
      await write((stages) => stages.map((stage) => (stage.id === id ? saved : stage)));
    },
  });

  const remove = useMutation({
    ...shared,
    mutationFn: async (id: string) => {
      await removedOrGone(answer(api.DELETE("/api/stages/{id}", { params: { path: { id } } })), id, (signal) =>
        answer(api.GET("/api/stages", { signal })),
      );
      await write((stages) => stages.filter((stage) => stage.id !== id));
    },
  });

  return {
    move: (id: string, by: 1 | -1) => move.mutateAsync({ id, by, refusalsSeen: refusals.current }),
    add: add.mutateAsync,
    rename: rename.mutateAsync,
    setSimple: setSimple.mutateAsync,
    remove: remove.mutateAsync,
  };
}
