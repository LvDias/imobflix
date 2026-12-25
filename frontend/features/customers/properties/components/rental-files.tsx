"use client";

import { useId, useRef, useState } from "react";
import { toast } from "sonner";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { DocumentUpload, uploadFailure, type UploadDocument } from "@/features/customers/shared/components/document-upload";
import { FileList } from "@/features/customers/shared/components/file-list";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { ApiError } from "@/lib/api/client";
import { useRentalFiles, type RentalFileKind } from "../api/use-rental-files";

const kinds: Record<RentalFileKind, string> = { contract: "Contrato", inspection: "Vistoria" };

// Not from who went on to something else while the file was being sent.
function focusRefusal(node: HTMLElement | null) {
  const { activeElement } = document;
  if (activeElement === document.body || node?.closest("[role=group]")?.contains(activeElement)) focusOnMount(node);
}

export function RentalFiles({ propertyId, rentalId, hidden }: { propertyId: string; rentalId: string; hidden?: boolean }) {
  const titleId = useId();
  const groupRef = useRef<HTMLDivElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { query, upload, gone, remove, addressOf } = useRentalFiles(propertyId, rentalId);
  const [refusal, setRefusal] = useState<string>();

  // The refusal may take the sending away, and what it said must stay.
  const send: UploadDocument<RentalFileKind> = async (document, options) => {
    setRefusal(undefined);
    try {
      await upload(document, options);
    } catch (error) {
      if (error instanceof ApiError && error.status === 409) setRefusal(failureText(error));
      // Closed, or gone to the earlier rentals, it has nowhere to say it.
      const isSeen = groupRef.current && !groupRef.current.hidden;
      if (!isSeen && !options.signal.aborted && error instanceof Error) {
        toast.error("Um arquivo da locação não foi enviado.", {
          description: uploadFailure(error),
          ...lastingNotice,
        });
      }
      throw error;
    }
  };

  return (
    <div ref={groupRef} role="group" hidden={hidden} aria-labelledby={titleId} className="space-y-4 border-t pt-4">
      <h4 ref={headingRef} id={titleId} tabIndex={-1} className="text-sm font-semibold">
        Arquivos da locação
      </h4>
      <RecordBlock query={query} headingRef={headingRef} what="os arquivos da locação">
        {({ can_remove, can_send, data: files }) => (
          <>
            {files.every(({ kind }) => kind !== "contract") && <p className="text-sm">Falta o contrato assinado.</p>}
            <FileList
              files={files}
              kinds={kinds}
              addressOf={addressOf}
              headingRef={headingRef}
              onRemove={can_remove ? remove : undefined}
              onGone={gone}
            />
            {can_send ? (
              <div className="border-t pt-4">
                <DocumentUpload kinds={kinds} savedCount={files.length} upload={send}>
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
  );
}
