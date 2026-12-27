import { queryOptions, useMutation, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { failureText, isStale } from "@/components/shared/failure-text";
import { dropDoubt, giveFocusBack, isStillInDoubt, lastingNotice, sayDoubt } from "@/components/shared/lasting-notice";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { changeNotSaved } from "@/components/shared/messages";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];
export type MySite = Schemas["MySiteDto"];
export type Template = Schemas["SiteTemplateDto"];
export type ReadyLook = Schemas["SiteReadyLookDto"];

// Everything of the own site starts with this key: a change of its look also changes the preview.
const siteKey = ["my-site"];
const mySiteKey = [...siteKey, "settings"];

export const mySiteQuery = queryOptions({
  queryKey: mySiteKey,
  queryFn: async () => {
    const { data, error, response } = await api.GET("/api/site");
    if (!data) throw new ApiError(response, error);
    return data.data;
  },
});

export const templatesQuery = queryOptions({
  queryKey: [...siteKey, "templates"],
  queryFn: async () => {
    const { data, error, response } = await api.GET("/api/site/templates");
    if (!data) throw new ApiError(response, error);
    return data.data.ready;
  },
});

export const previewKey = [...siteKey, "preview"];

export const maybeChanged = "Não deu para confirmar se o modelo foi trocado. Confira antes de repetir.";
export const doubt = "site-look";

const readAgain = (client: QueryClient) => client.invalidateQueries({ queryKey: siteKey });

async function save(client: QueryClient, request: Promise<{ data?: { data: MySite }; error?: Schemas["ErrorBody"]; response: Response }>) {
  try {
    const { data, error, response } = await request;
    if (!data) throw new ApiError(response, error);
    await client.cancelQueries({ queryKey: siteKey });
    client.setQueryData(mySiteKey, data.data);
    dropDoubt(doubt);
    toast.success("Modelo trocado.", {
      duration: 10_000,
      classNames: lastingNotice.classNames,
      ...(data.data.has_previous_look && {
        action: {
          label: "Voltar ao anterior",
          onClick: () => {
            giveFocusBack();
            void undo(client, data.data.version);
          },
        },
      }),
    });
    return data.data;
  } finally {
    void readAgain(client);
  }
}

// Only one at a time: the notice and the row of "Meu site" may both be on the screen.
let isUndoing = false;

// It has no page of its own to say what went wrong.
async function undo(client: QueryClient, version: number) {
  if (isUndoing) return;
  isUndoing = true;
  try {
    await save(client, api.POST("/api/site/look/undo", { body: { version } }));
  } catch (error) {
    if (!(error instanceof Error)) throw error;
    if (isUnconfirmed(error) || isStillInDoubt(error, doubt)) sayDoubt(doubt, maybeChanged);
    else toast.error(isStale(error) ? changeNotSaved : failureText(error));
  } finally {
    isUndoing = false;
  }
}

export function useChangeLook() {
  const client = useQueryClient();
  return useMutation({
    networkMode: "always",
    mutationFn: (body: Schemas["ChangeSiteLookBody"]) => save(client, api.PUT("/api/site/look", { body })),
  });
}

export function useUndoLook() {
  const client = useQueryClient();
  return useMutation({ networkMode: "always", mutationFn: (version: number) => undo(client, version) });
}
