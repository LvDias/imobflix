import { useQuery, useQueryClient } from "@tanstack/react-query";
import { rereadOverviewIfRefused } from "@/components/shared/property-overview";
import { removedOrGone } from "@/components/shared/lost-write";
import { rereadAfter, thenReread } from "@/components/shared/read-again";
import { answer } from "@/features/customers/shared/api/answer";
import { previewFile, rereadIfPlaceIsGone } from "@/features/customers/shared/api/use-files";
import type { UploadDocument } from "@/features/customers/shared/components/document-upload";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";

export type PropertyFileKind = components["schemas"]["PropertyDocumentKindDto"];

export function usePropertyFiles(id: string) {
  const queryClient = useQueryClient();
  const queryKey = ["customers", "property-files", id];
  const path = { id };
  const read = (signal: AbortSignal) => answer(api.GET("/api/properties/{id}/documents", { params: { path }, signal }));
  const query = useQuery({ queryKey, queryFn: ({ signal }) => read(signal) });
  const reload = () => queryClient.invalidateQueries({ queryKey });

  const upload: UploadDocument<PropertyFileKind> = async ({ file, kind }, { onProgress, signal }) => {
    try {
      await rereadOverviewIfRefused(
        queryClient,
        id,
        answer(
          api.POST("/api/properties/{id}/documents", {
            params: { path, query: { kind }, header: { "X-File-Name": encodeURIComponent(file.name) } },
            body: "",
            bodySerializer: () => file,
            headers: { "Content-Type": "application/octet-stream" },
            fetch: sendWithProgress(onProgress),
            signal,
          }),
        ),
      );
    } catch (error) {
      // The property was removed, or lost the data of its owner, after the page was read.
      if (error instanceof ApiError && error.status === 409) void queryClient.invalidateQueries({ queryKey: ["properties"] });
      await rereadIfPlaceIsGone(queryClient, ["properties", "record", id], error);
      await rereadAfter(reload, error);
      throw error;
    }
    await rereadAfter(reload);
  };

  return {
    query,
    reload,
    upload,
    remove(document_id: string) {
      const request = api
        .DELETE("/api/properties/{id}/documents/{document_id}", { params: { path: { id, document_id } } })
        .then(({ error, response }) => {
          if (!response.ok) throw new ApiError(response, error);
        });
      return thenReread(
        rereadOverviewIfRefused(queryClient, id, removedOrGone(request, document_id, read)),
        reload,
      );
    },
    async addressOf(document_id: string) {
      const { url } = await answer(
        api.POST("/api/properties/{id}/documents/{document_id}/reveals", { params: { path: { id, document_id } } }),
      );
      return url;
    },
    previewOf: (document_id: string, signal: AbortSignal) =>
      previewFile(
        api.POST("/api/properties/{id}/documents/{document_id}/previews", {
          params: { path: { id, document_id } },
          parseAs: "blob",
          signal,
        }),
      ),
  };
}
