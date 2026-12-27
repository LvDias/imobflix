import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { beforeSending, isUnconfirmed } from "@/components/shared/form-sheet";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { written } from "../catalog";

export type Panel = components["schemas"]["DashboardDto"];

const panelsKey = ["dashboards", "panels"];
const readPanels = () => answer(api.GET("/api/dashboards"));

export function useSavedPanels() {
  return useQuery({ queryKey: panelsKey, queryFn: readPanels });
}

/** Of one form, from its opening: a panel has no code of the sending, so this is what tells a second try from a second panel. */
export type Sending = {
  /** The panels that were there before the first try of making one. */
  before?: string[];
  /** What was sent and had no answer: any of them may be what is saved now. */
  lost: string[];
};
type Arrangement = Pick<Panel, "name" | "cards">;
type Saving = Arrangement & {
  /** The one that the page read, which is what the person changed. Null makes another. */
  base: Panel | null;
  /** Erased in another place meanwhile, it is made again. Without this, the 404 is for who asked. */
  remakes?: boolean;
  sending: Sending;
};

const textOf = ({ name, cards }: Arrangement) => JSON.stringify([name, written(cards)]);

const put = ({ id, version }: Panel, { name, cards }: Arrangement) =>
  answer(api.PUT("/api/dashboards/{id}", { params: { path: { id } }, body: { version, name, cards } }));

async function create(panel: Arrangement, sending: Sending): Promise<Panel> {
  const reading = readPanels();
  const now = await (sending.lost.length > 0 ? reading : beforeSending(reading));
  const before = (sending.before ??= now.map(({ id }) => id));
  const mine = now.find((each) => !before.includes(each.id) && sending.lost.includes(textOf(each)));
  if (!mine) return answer(api.POST("/api/dashboards", { body: panel }));
  return textOf(mine) === textOf(panel) ? mine : put(mine, panel);
}

async function change(base: Panel, panel: Arrangement, sending: Sending, remakes: boolean): Promise<Panel> {
  let from = base;
  if (sending.lost.length > 0) {
    const now = (await readPanels()).find(({ id }) => id === base.id);
    if (now && now.version !== base.version) {
      if (textOf(now) === textOf(panel)) return now;
      // Changed since the lost answer: what is there is of this person, and the new version of it.
      if (!sending.lost.includes(textOf(now))) throw new ApiError(new Response(null, { status: 409 }), { error: { code: "conflict", message: "" } });
      from = now;
    }
  }
  try {
    return await put(from, panel);
  } catch (error) {
    if (remakes && error instanceof ApiError && error.status === 404) return create(panel, sending);
    throw error;
  }
}

async function save({ base, name, cards, sending, remakes = false }: Saving) {
  const panel = { name, cards };
  try {
    return await (base ? change(base, panel, sending, remakes) : create(panel, sending));
  } catch (error) {
    if (error instanceof Error && isUnconfirmed(error)) sending.lost.push(textOf(panel));
    throw error;
  }
}

export function useSavePanel() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: save,
    onSuccess: async (panel, { base }) => {
      // A reading that began before would bring the list without it.
      await queryClient.cancelQueries({ queryKey: panelsKey });
      queryClient.setQueryData<Panel[]>(panelsKey, (panels = []) =>
        panels.some(({ id }) => id === panel.id)
          ? panels.map((each) => (each.id === panel.id ? panel : each))
          : // Made again, it has another id: the erased one must not stay beside it.
            [...panels.filter(({ id }) => id !== base?.id), panel],
      );
    },
  });
}

async function remove(id: string) {
  const { error, response } = await api.DELETE("/api/dashboards/{id}", { params: { path: { id } } });
  // Already gone, perhaps by a first try whose answer was lost.
  if (!response.ok && response.status !== 404) throw new ApiError(response, error);
}

export const useRemovePanel = () => useMutation({ mutationFn: remove });

/** Apart from the removal: without its panel, the sheet that asked for it would leave the screen before it closes. */
export function useForgetPanel() {
  const queryClient = useQueryClient();
  return async (removed: string) => {
    await queryClient.cancelQueries({ queryKey: panelsKey });
    queryClient.setQueryData<Panel[]>(panelsKey, (panels = []) => panels.filter(({ id }) => id !== removed));
  };
}
