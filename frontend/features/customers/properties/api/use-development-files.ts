import { useQuery, useQueryClient } from "@tanstack/react-query";
import { removedOrGone } from "@/components/shared/lost-write";
import { rereadAfter, thenReread } from "@/components/shared/read-again";
import { answer } from "@/features/customers/shared/api/answer";
import { previewFile, rereadIfPlaceIsGone } from "@/features/customers/shared/api/use-files";
import type { UploadDocument } from "@/features/customers/shared/components/document-upload";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";

export type DevelopmentFileKind = components["schemas"]["DevelopmentFileKindDto"];

export function useDevelopmentFiles(id: string) {
  const queryClient = useQueryClient();
  const queryKey = ["customers", "development-files", id];
  const path = { id };
  const read = (signal: AbortSignal) => answer(api.GET("/api/developments/{id}/files", { params: { path }, signal }));
  const query = useQuery({ queryKey, queryFn: ({ signal }) => read(signal) });
  const reload = () => queryClient.invalidateQueries({ queryKey });

  const upload: UploadDocument<DevelopmentFileKind> = async ({ file, kind }, { onProgress, signal }) => {
    try {
      await answer(
        api.POST("/api/developments/{id}/files", {
          params: { path, query: { kind }, header: { "X-File-Name": encodeURIComponent(file.name) } },
          body: "",
          bodySerializer: () => file,
          headers: { "Content-Type": "application/octet-stream" },
          fetch: sendWithProgress(onProgress),
          signal,
        }),
      );
    } catch (error) {
      // The development was removed after the page was read.
      if (error instanceof ApiError && error.status === 409) void queryClient.invalidateQueries({ queryKey: ["properties"] });
      await rereadIfPlaceIsGone(queryClient, ["properties", "developments", "record", id], error);
      await rereadAfter(reload, error);
      throw error;
    }
    await rereadAfter(reload);
  };

  return {
    query,
    reload,
    upload,
    remove(file_id: string) {
      const request = api
        .DELETE("/api/developments/{id}/files/{file_id}", { params: { path: { id, file_id } } })
        .then(({ error, response }) => {
          if (!response.ok) throw new ApiError(response, error);
        });
      return thenReread(removedOrGone(request, file_id, read), reload);
    },
    async addressOf(file_id: string) {
      const { url } = await answer(
        api.POST("/api/developments/{id}/files/{file_id}/reveals", { params: { path: { id, file_id } } }),
      );
      return url;
    },
    previewOf: (file_id: string, signal: AbortSignal) =>
      previewFile(
        api.POST("/api/developments/{id}/files/{file_id}/previews", {
          params: { path: { id, file_id } },
          parseAs: "blob",
          signal,
        }),
      ),
  };
}
