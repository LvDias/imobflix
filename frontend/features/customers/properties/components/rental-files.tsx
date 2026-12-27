"use client";

import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { isFocusAround } from "@/components/shared/focus-next";
import { Fold } from "@/components/shared/fold";
import { FormAlert } from "@/components/shared/form-alert";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { useRowNote } from "@/components/shared/record-rows";
import { DocumentUpload, fileNote, fileNotSent, fileOnItsWay, uploadFailure, type UploadDocument } from "@/features/customers/shared/components/document-upload";
import { FileList } from "@/features/customers/shared/components/file-list";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { ApiError } from "@/lib/api/client";
import { useRentalFiles, type RentalFileKind } from "../api/use-rental-files";

const kinds: Record<RentalFileKind, string> = { contract: "Contrato", inspection: "Vistoria" };

// Read again when the question opens: one sent in another tab would be erased without being seen.
export function FilesThatLeave({ propertyId, rentalId }: { propertyId: string; rentalId: string }) {
  const { data, isError, isFetching, refetch } = useRentalFiles(propertyId, rentalId).query;
  useEffect(() => void refetch({ cancelRefetch: false }), [refetch]);
  const files = isFetching || isError ? [] : (data?.data ?? []);
  return (
    <div className="space-y-2 text-sm">
      {/* Only the sentence is announced: the names are read in the list. */}
      <p role="status" className={files.length > 0 ? "font-semibold" : undefined}>
        {isFetching
          ? "Conferindo os arquivos…"
          : isError
            ? "Não foi possível conferir os arquivos. Se houver algum, ele também é apagado."
            : files.length === 0
              ? "Nenhum arquivo enviado."
              : `Arquivos que serão apagados (${files.length}):`}
      </p>
      {files.length > 0 && (
        <ul tabIndex={0} aria-label="Arquivos que serão apagados" className="max-h-40 list-disc overflow-y-auto pl-5">
          {files.map(({ id, kind, file_name }) => (
            <li key={id} className="wrap-anywhere">
              {kinds[kind]}: {file_name}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

// Not from who went on to something else while the file was being sent.
function focusRefusal(node: HTMLElement | null) {
  if (isFocusAround(node) || node?.closest("[role=group]")?.contains(document.activeElement)) focusOnMount(node);
}

export function RentalFiles({
  propertyId,
  rentalId,
  about,
  hasEnded = false,
}: {
  propertyId: string;
  rentalId: string;
  about?: string;
  // Its files are only asked for when somebody opens them.
  hasEnded?: boolean;
}) {
  const groupRef = useRef<HTMLDivElement>(null);
  const titleRef = useRef<HTMLButtonElement>(null);
  const [choice, setChoice] = useState<boolean>();
  const isAsked = !hasEnded || choice !== undefined;
  const { query, upload, gone, remove, addressOf, previewOf } = useRentalFiles(propertyId, rentalId, isAsked);
  const [refusal, setRefusal] = useState<string>();
  const [sending, setSending] = useState<string>();
  const hasNoContract = query.data?.data.every(({ kind }) => kind !== "contract");
  useRowNote(!hasEnded && hasNoContract && "Falta o contrato assinado", true);
  // Said here too: the refusal may take the sending away.
  useRowNote(sending, true);
  // It opens by itself when the contract is missing, and never closes by itself: a file may be on its way.
  const [wasMissing, setWasMissing] = useState(false);
  if (!hasEnded && hasNoContract && !wasMissing) setWasMissing(true);
  const isOpen = choice ?? wasMissing;

  // The refusal may take the sending away, and what it said must stay.
  const send: UploadDocument<RentalFileKind> = async (document, options) => {
    setRefusal(undefined);
    setSending(fileOnItsWay);
    options.signal.addEventListener("abort", () => setSending(undefined));
    try {
      await upload(document, options);
      setSending(undefined);
    } catch (error) {
      if (!options.signal.aborted && error instanceof Error) setSending(fileNote(error));
      if (error instanceof ApiError && error.status === 409) setRefusal(failureText(error));
      // Closed, or gone to the earlier rentals, it has nowhere to say it.
      const isSeen = groupRef.current && !groupRef.current.closest("[hidden]");
      if (!isSeen && !options.signal.aborted && error instanceof Error) {
        toast.error(fileNote(error) === fileNotSent ? "Um arquivo da locação não foi enviado." : "Confira se o arquivo da locação foi enviado.", {
          description: uploadFailure(error),
          ...lastingNotice,
        });
      }
      throw error;
    }
  };

  return (
    <Fold
      ref={titleRef}
      title="Arquivos"
      about={about}
      summary={isAsked ? [sending, filesSummary(query)].filter(Boolean).join(" · ") : "Abra para ver"}
      isOpen={isOpen}
      onToggle={() => setChoice(!isOpen)}
    >
      <div ref={groupRef} role="group" aria-label="Arquivos da locação" className="space-y-4">
        <RecordBlock query={query} headingRef={titleRef} what="os arquivos da locação">
          {({ can_remove, can_send, data: files }) => (
            <>
              {hasNoContract && <p className="text-sm">Falta o contrato assinado.</p>}
              <FileList
                files={files}
                kinds={kinds}
                addressOf={addressOf}
                previewOf={previewOf}
                headingRef={titleRef}
                onRemove={can_remove ? remove : undefined}
                onGone={gone}
              />
              {can_send ? (
                <div className="border-t pt-4">
                  <DocumentUpload kinds={kinds} savedCount={files.length} upload={send} onRefused={() => setSending(fileNotSent)}>
                    {files.length > 0 && (
                      <p className="text-sm text-muted-foreground">
                        Para trocar um arquivo, envie o novo e depois remova o antigo.
                      </p>
                    )}
                  </DocumentUpload>
                </div>
              ) : (
                refusal && (
                  <div ref={focusRefusal} tabIndex={-1}>
                    <FormAlert>{refusal}</FormAlert>
                  </div>
                )
              )}
            </>
          )}
        </RecordBlock>
      </div>
    </Fold>
  );
}

// A reading that failed says so, and nothing of what was there before it.
function filesSummary({ data, isError }: ReturnType<typeof useRentalFiles>["query"]) {
  if (isError) return "Não foi possível carregar";
  if (!data) return "Carregando…";
  const { length } = data.data;
  if (data.data.every(({ kind }) => kind !== "contract")) return "Falta o contrato assinado";
  return `${length} ${length === 1 ? "arquivo" : "arquivos"}, com o contrato assinado`;
}
