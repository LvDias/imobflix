import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { doneOrThrow } from "@/components/shared/lost-write";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";
import { assistantTextVersion } from "../text-version";

export type Assistant = components["schemas"]["AssistantDto"];

export const choosesPersonalBooks = ({ status, personal_books }: Assistant) =>
  status === "on" && Boolean(personal_books?.exists);

export const assistantKey = ["assistant"];

export async function readAssistant(signal?: AbortSignal) {
  const { data, error, response } = await api.GET("/api/assistant", { signal });
  if (response.status === 404) return null;
  if (!data) throw new ApiError(response, error);
  return data.data;
}

// Without an answer, what the server says now is the answer when it is as asked.
async function orAsAsked(write: Promise<Assistant>, isAsked: (assistant: Assistant) => boolean) {
  let saved!: Assistant;
  const request = write.then((assistant) => {
    saved = assistant;
  });
  await doneOrThrow(request, async (signal) => {
    const now = await readAssistant(signal);
    if (now) saved = now;
    return now && isAsked(now);
  });
  return saved;
}

// null: the server has no chat for this account, and nothing about it may appear.
export function useAssistant() {
  const { data: user } = useCurrentUser();
  return useQuery({
    queryKey: assistantKey,
    enabled: Boolean(user?.workspace),
    // Every place that shows the entry reads this, also those that open later, such as "Mais".
    staleTime: 60_000,
    queryFn: () => readAssistant(),
  });
}

// Both fail at once without a connection: an acceptance never waits to go out after the person gave up.
// Both send the version this page drew, never the one the API asks for: that is what the person read.
export function useChooseAssistant() {
  const client = useQueryClient();
  return useMutation({
    networkMode: "always",
    mutationFn: (enabled: boolean) => {
      const request = api
        .PUT("/api/assistant", { body: { enabled, text_version: assistantTextVersion } })
        .then(({ data, error, response }) => {
          if (!data) throw new ApiError(response, error);
          return data.data;
        });
      // Turning it on is an acceptance, which another person may have given meanwhile: only the answer says it.
      return enabled ? request : orAsAsked(request, ({ status }) => status === "off");
    },
    onSuccess: (assistant) => client.setQueryData(assistantKey, assistant),
    onError: () => client.invalidateQueries({ queryKey: assistantKey }),
  });
}

export function useChoosePersonalBooks() {
  const client = useQueryClient();
  return useMutation({
    networkMode: "always",
    mutationFn: (enabled: boolean) => {
      const request = api
        .PUT("/api/assistant/personal-books", { body: { enabled } })
        .then(({ data, error, response }) => {
          if (!data) throw new ApiError(response, error);
          return data.data;
        });
      return orAsAsked(request, ({ personal_books }) => personal_books?.enabled === enabled);
    },
    onSuccess: (assistant) => client.setQueryData(assistantKey, assistant),
    onError: () => client.invalidateQueries({ queryKey: assistantKey }),
  });
}

export function useAcceptAssistantText() {
  const client = useQueryClient();
  return useMutation({
    networkMode: "always",
    mutationFn: async () => {
      const { error, response } = await api.POST("/api/assistant/acceptances", {
        body: { text_version: assistantTextVersion },
      });
      if (!response.ok) throw new ApiError(response, error);
    },
    onSuccess: () =>
      client.setQueryData<Assistant | null>(assistantKey, (assistant) => assistant && { ...assistant, accepted: true }),
    onError: () => client.invalidateQueries({ queryKey: assistantKey }),
  });
}
