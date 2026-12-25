import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { beforeSending } from "@/components/shared/form-sheet";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { written, type Card } from "../catalog";

export type Panel = components["schemas"]["DashboardDto"];

const panelsKey = ["dashboards", "panels"];
const readPanels = () => answer(api.GET("/api/dashboards"));

// shortcut: only the first panel of the person, when the page lets them have more than one.
export function useSavedPanel() {
  return useQuery({ queryKey: panelsKey, queryFn: readPanels, select: (panels) => panels.at(0) ?? null });
}

type Saving = {
  cards: Card[];
  /** The one that the page read, which is what the person changed. */
  base: Panel | null;
  /** The ones sent before whose answer was lost: any of them may be what is saved now. */
  lost: string[];
};

async function save({ cards, base, lost }: Saving): Promise<Panel> {
  let from = base;
  if (!base || lost.length > 0) {
    // A panel has no code of the sending: without this, a second try would make a second panel, or say that somebody
    // else changed what this person had just saved.
    const reading = readPanels();
    const now = (await (lost.length > 0 ? reading : beforeSending(reading))).at(0);
    if (now && (now.id !== base?.id || now.version !== base.version)) {
      const there = written(now.cards);
      if (there === written(cards)) return now;
      // Changed since the lost answer: what is there is of this person, and the new version of it.
      if (lost.includes(there)) from = now;
      else throw new ApiError(new Response(null, { status: 409 }), { error: { code: "conflict", message: "" } });
    }
  }
  if (!from) return answer(api.POST("/api/dashboards", { body: { name: "Painel", cards } }));
  const { id, name, version } = from;
  try {
    return await answer(api.PUT("/api/dashboards/{id}", { params: { path: { id } }, body: { version, name, cards } }));
  } catch (error) {
    // Erased in another place meanwhile: made again, unless there is already another one there.
    if (base && error instanceof ApiError && error.status === 404) return save({ cards, base: null, lost });
    throw error;
  }
}

export function useSavePanel() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: save,
    // Made again, it has another id: the erased one must not wait behind it.
    onSuccess: (panel, { base }) =>
      queryClient.setQueryData<Panel[]>(panelsKey, (panels = []) => [panel, ...panels.filter(({ id }) => id !== panel.id && id !== base?.id)]),
  });
}

async function remove(id: string) {
  try {
    await answer(api.DELETE("/api/dashboards/{id}", { params: { path: { id } } }));
  } catch (error) {
    // Already gone, perhaps by a first try whose answer was lost.
    if (!(error instanceof ApiError && error.status === 404)) throw error;
  }
}

export function useRemovePanel() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: remove,
    onSuccess: (_, removed) =>
      queryClient.setQueryData<Panel[]>(panelsKey, (panels = []) => panels.filter(({ id }) => id !== removed)),
  });
}
