import { useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { removedOrGone } from "@/components/shared/lost-write";
import { rereadAfter, thenReread } from "@/components/shared/read-again";
import { refusalOf } from "@/components/shared/use-refused-record";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";
import { uploadFailure, type UploadDocument } from "../components/document-upload";
import { answer } from "./answer";
import { requirePlace } from "./require-place";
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

export function useFiles(place: Place) {
  const queryClient = useQueryClient();
  const read = (signal: AbortSignal) => answer(api.GET("/api/contact-documents", { params: { query: place }, signal }));
  const query = useQuery({
    ...keptForReturn,
    queryKey: ["customers", "files", place],
    queryFn: ({ signal }) => read(signal),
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
        await rereadAfter(reload, error);
        throw error;
      }
      await rereadAfter(reload);
    };

  return {
    query,
    uploadTo,
    reload,
    remove: (id: string, { deal_id }: CustomerFile) =>
      thenReread(
        removedOrGone(answer(api.DELETE("/api/contact-documents/{id}", { params: { path: { id } } })), id, async (signal) => {
          const files = await read(signal);
          await requirePlace({ ...place, ...(deal_id && { deal_id }) }, signal);
          return files;
        }),
        reload,
      ),
  };
}

export async function fileAddress(id: string) {
  const { url } = await answer(api.POST("/api/contact-documents/{id}/reveals", { params: { path: { id } } }));
  return url;
}

/** The file itself, to be drawn small. The type is the one that the API says. */
export async function previewFile(request: Promise<{ data?: Blob; error?: ConstructorParameters<typeof ApiError>[1]; response: Response }>) {
  const { data, error, response } = await request;
  if (!data) throw new ApiError(response, error);
  return new File([data], "", { type: data.type });
}

export const filePreview = (id: string, signal: AbortSignal) =>
  previewFile(api.POST("/api/contact-documents/{id}/previews", { params: { path: { id } }, parseAs: "blob", signal }));
