import { useQuery, useQueryClient } from "@tanstack/react-query";
import { rereadOverviewIfRefused } from "@/components/shared/property-overview";
import { rereadAfter } from "@/components/shared/read-again";
import { answer } from "@/features/customers/shared/api/answer";
import { rereadIfPlaceIsGone } from "@/features/customers/shared/api/use-files";
import type { UploadDocument } from "@/features/customers/shared/components/document-upload";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";

export type PropertyFileKind = components["schemas"]["PropertyDocumentKindDto"];

export function usePropertyFiles(id: string) {
  const queryClient = useQueryClient();
  const queryKey = ["customers", "property-files", id];
  const path = { id };
  const query = useQuery({
    queryKey,
    queryFn: ({ signal }) => answer(api.GET("/api/properties/{id}/documents", { params: { path }, signal })),
  });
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
    async remove(document_id: string) {
      await rereadOverviewIfRefused(
        queryClient,
        id,
        api
          .DELETE("/api/properties/{id}/documents/{document_id}", { params: { path: { id, document_id } } })
          .then(({ error, response }) => {
            if (!response.ok) throw new ApiError(response, error);
          }),
      );
      await reload();
    },
    async addressOf(document_id: string) {
      const { url } = await answer(
        api.POST("/api/properties/{id}/documents/{document_id}/reveals", { params: { path: { id, document_id } } }),
      );
      return url;
    },
  };
}
