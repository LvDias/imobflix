import { keepPreviousData, useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { justRead } from "@/components/shared/just-read";
import { rereadPropertyAfter } from "@/components/shared/property-overview";
import { answer } from "@/features/customers/shared/api/answer";
import { api, ApiError } from "@/lib/api/client";
import { joinPages, pages } from "@/lib/api/pages";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";

type Schemas = components["schemas"];

export type Authorization = Schemas["PropertyAuthorizationDto"];
export type AuthorizationTerms = Schemas["PropertyAuthorizationTerms"];
export type Situation = Schemas["PropertyAuthorizationSituationDto"];
export type Standing = Schemas["PropertyAuthorizationStandingDto"];
export type Purpose = Schemas["PropertyPurposeDto"];
export type AuthorizationChange = Schemas["PropertyAuthorizationChangeDto"];

const authorizationsKey = ["customers", "property-authorizations"];

const readSituation = (id: string, signal?: AbortSignal) =>
  answer(api.GET("/api/properties/{id}/authorizations/situation", { params: { path: { id } }, signal }));

const earlyReadings = new Map<string, Promise<Situation[]>>();

// Asks for the situation together with the property. Only the first version of it that comes takes this answer, and once: any
// other one is asked for again.
export function useEarlySituation(id: string, isAsked: boolean) {
  useEffect(() => {
    if (!isAsked) return;
    const reading = readSituation(id);
    const forget = () => {
      if (earlyReadings.get(id) === reading) earlyReadings.delete(id);
    };
    const forgetSoon = () => void setTimeout(forget, justRead.staleTime);
    earlyReadings.set(id, reading);
    reading.then(forgetSoon, forgetSoon);
  }, [id, isAsked]);
  useEffect(() => () => void earlyReadings.delete(id), [id]);
}

// The version is in the key because the purposes of the property decide what is asked for.
export function useAuthorizationSituation({ id, version }: { id: string; version?: number }, isAllowed = true) {
  return useQuery({
    queryKey: [...authorizationsKey, id, "situation", version],
    queryFn: ({ signal }) => {
      const early = earlyReadings.get(id);
      earlyReadings.delete(id);
      return early ?? readSituation(id, signal);
    },
    placeholderData: keepPreviousData,
    ...justRead,
    enabled: isAllowed && version !== undefined,
  });
}

export function useAuthorizations(id: string, enabled = true) {
  return useQuery({
    queryKey: [...authorizationsKey, id, "list"],
    queryFn: ({ signal }) => answer(api.GET("/api/properties/{id}/authorizations", { params: { path: { id } }, signal })),
    enabled,
  });
}

export function useAuthorizationChanges(id: string, authorization_id: string) {
  return useInfiniteQuery({
    queryKey: [...authorizationsKey, id, "changes", authorization_id],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/properties/{id}/authorizations/{authorization_id}/changes", {
        params: { path: { id, authorization_id }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    // The API gives these rows no id.
    select: (loaded) =>
      joinPages({
        pages: loaded.pages.map(({ data, meta }) => ({
          meta,
          data: data.map((row) => ({ ...row, id: `${row.changed_at} ${row.kind}` })),
        })),
      }),
  });
}

export async function authorizationFileAddress(id: string, authorization_id: string) {
  const { url } = await answer(
    api.POST("/api/properties/{id}/authorizations/{authorization_id}/file/reveals", {
      params: { path: { id, authorization_id } },
    }),
  );
  return url;
}

type OnProgress = Parameters<typeof sendWithProgress>[0];

export function useAuthorizationWrites(id: string) {
  const queryClient = useQueryClient();

  const done = (request: Promise<unknown>) => rereadPropertyAfter(queryClient, authorizationsKey, request);

  return {
    readAgain: () => queryClient.invalidateQueries({ queryKey: [...authorizationsKey, id] }),
    register: (action_id: string, terms: AuthorizationTerms, file: File | null, onProgress: OnProgress) =>
      done(
        answer(
          api.POST("/api/properties/{id}/authorizations", {
            params: { path: { id }, query: { action_id } },
            body: { terms },
            bodySerializer: () => {
              const form = new FormData();
              form.set("terms", JSON.stringify(terms));
              if (file) form.set("file", file);
              return form;
            },
            fetch: sendWithProgress(onProgress),
          }),
        ),
      ),
    correct: ({ id: authorization_id, version }: Authorization, terms: AuthorizationTerms) =>
      done(
        answer(
          api.PUT("/api/properties/{id}/authorizations/{authorization_id}", {
            params: { path: { id, authorization_id } },
            body: { version, terms },
          }),
        ),
      ),
    end: ({ id: authorization_id, version }: Authorization, last_day: string) =>
      done(
        answer(
          api.POST("/api/properties/{id}/authorizations/{authorization_id}/ending", {
            params: { path: { id, authorization_id } },
            body: { version, last_day },
          }),
        ),
      ),
    sendFile: (
      { id: authorization_id, version }: Authorization,
      { file, replaces_file }: { file: File; replaces_file: boolean },
      onProgress: OnProgress,
    ) =>
      done(
        answer(
          api.POST("/api/properties/{id}/authorizations/{authorization_id}/file", {
            params: {
              path: { id, authorization_id },
              query: { version, replaces_file },
              header: { "X-File-Name": encodeURIComponent(file.name) },
            },
            body: "",
            bodySerializer: () => file,
            headers: { "Content-Type": "application/octet-stream" },
            fetch: sendWithProgress(onProgress),
          }),
        ),
      ),
  };
}
