import { keepPreviousData, useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { answer } from "@/features/customers/shared/api/answer";
import { api, ApiError } from "@/lib/api/client";
import { joinPages, pages } from "@/lib/api/pages";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";
import type { Property } from "./use-property";

type Schemas = components["schemas"];

export type Authorization = Schemas["PropertyAuthorizationDto"];
export type AuthorizationTerms = Schemas["PropertyAuthorizationTerms"];
export type Situation = Schemas["PropertyAuthorizationSituationDto"];
export type Standing = Schemas["PropertyAuthorizationStandingDto"];
export type Purpose = Schemas["PropertyPurposeDto"];
export type AuthorizationChange = Schemas["PropertyAuthorizationChangeDto"];

const authorizationsKey = ["customers", "property-authorizations"];

// The version is in the key because the purposes of the property decide what is asked for.
export function useAuthorizationSituation({ id, version }: Property) {
  return useQuery({
    queryKey: [...authorizationsKey, id, "situation", version],
    queryFn: ({ signal }) =>
      answer(api.GET("/api/properties/{id}/authorizations/situation", { params: { path: { id } }, signal })),
    placeholderData: keepPreviousData,
  });
}

export function useAuthorizations(id: string) {
  return useQuery({
    queryKey: [...authorizationsKey, id, "list"],
    queryFn: ({ signal }) => answer(api.GET("/api/properties/{id}/authorizations", { params: { path: { id } }, signal })),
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

  // Also after a refusal: it often means that something changed meanwhile.
  async function done(request: Promise<unknown>) {
    try {
      await request;
    } finally {
      void queryClient.invalidateQueries({ queryKey: ["properties"] });
      await queryClient.invalidateQueries({ queryKey: authorizationsKey });
    }
  }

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
