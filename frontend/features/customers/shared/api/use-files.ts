import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";
import type { UploadDocument } from "../components/document-upload";
import { answer } from "./answer";
import { keptForReturn } from "@/components/shared/kept-for-return";

export type CustomerFile = components["schemas"]["ContactDocumentDto"];
type Place = { contact_id?: string; deal_id?: string };

export function useFiles(place: Place) {
  const queryClient = useQueryClient();
  const query = useQuery({
    ...keptForReturn,
    queryKey: ["customers", "files", place],
    queryFn: ({ signal }) => answer(api.GET("/api/contact-documents", { params: { query: place }, signal })),
  });
  const reload = () => queryClient.invalidateQueries({ queryKey: ["customers", "files"] });

  const uploadTo =
    (target: Place): UploadDocument =>
    async ({ file, kind }, { onProgress, signal }) => {
      try {
        await answer(
          api.POST("/api/contact-documents", {
            params: { query: { ...target, kind }, header: { "X-File-Name": encodeURIComponent(file.name) } },
            body: "",
            bodySerializer: () => file,
            headers: { "Content-Type": "application/octet-stream" },
            fetch: sendWithProgress(onProgress),
            signal,
          }),
        );
      } finally {
        await reload();
      }
    };

  return {
    query,
    uploadTo,
    reload,
    async remove(id: string) {
      await answer(api.DELETE("/api/contact-documents/{id}", { params: { path: { id } } }));
      await reload();
    },
  };
}

export async function fileAddress(id: string) {
  const { url } = await answer(api.POST("/api/contact-documents/{id}/reveals", { params: { path: { id } } }));
  return url;
}
