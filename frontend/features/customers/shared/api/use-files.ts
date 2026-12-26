import { useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { whileOnline } from "@/components/shared/read-again";
import { refusalOf } from "@/components/shared/use-refused-record";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";
import { uploadFailure, type UploadDocument } from "../components/document-upload";
import { answer } from "./answer";
import { keptForReturn } from "@/components/shared/kept-for-return";

export type CustomerFile = components["schemas"]["ContactDocumentDto"];
type Place = { contact_id?: string; deal_id?: string };

// The list of files may come empty instead of refused, so the page of the record is asked whether it is still there. When it
// is not, it takes the sending away, and what became of the file is said outside.
export async function rereadIfPlaceIsGone(queryClient: QueryClient, queryKey: string[], error: unknown) {
  if (!(error instanceof ApiError && error.status === 404)) return;
  try {
    await queryClient.refetchQueries({ queryKey }, { throwOnError: true });
  } catch (refusal) {
    if (refusalOf(refusal)) toast.error(uploadFailure(error), lastingNotice);
  }
}

// Without an answer the person is told at once, and nobody waits for a reading that may need a network that is not there.
// With one, what it changed on the page comes first: a refusal may take the sending away.
export async function rereadAfterSending(reload: () => Promise<unknown>, error?: unknown) {
  if (error instanceof Error && isUnconfirmed(error)) void reload();
  else await whileOnline(reload());
}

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
      } catch (error) {
        const record = target.deal_id ? ["deal", target.deal_id] : ["contact", target.contact_id ?? ""];
        await rereadIfPlaceIsGone(queryClient, ["customers", ...record], error);
        await rereadAfterSending(reload, error);
        throw error;
      }
      await rereadAfterSending(reload);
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
