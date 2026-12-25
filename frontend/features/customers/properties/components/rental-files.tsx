"use client";

import { useId, useRef, useState } from "react";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { DocumentUpload, type UploadDocument } from "@/features/customers/shared/components/document-upload";
import { FileList } from "@/features/customers/shared/components/file-list";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { ApiError } from "@/lib/api/client";
import { useRentalFiles, type RentalFileKind } from "../api/use-rental-files";

const kinds: Record<RentalFileKind, string> = { contract: "Contrato", inspection: "Vistoria" };

export function RentalFiles({ propertyId, rentalId }: { propertyId: string; rentalId: string }) {
  const titleId = useId();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { query, upload, gone, remove, addressOf } = useRentalFiles(propertyId, rentalId);
  const [refusal, setRefusal] = useState<string>();

  // The refusal may take the sending away, and what it said must stay.
  const send: UploadDocument<RentalFileKind> = async (...document) => {
    setRefusal(undefined);
    try {
      await upload(...document);
    } catch (error) {
      if (error instanceof ApiError && error.status === 409) setRefusal(failureText(error));
      throw error;
    }
  };

  return (
    <div role="group" aria-labelledby={titleId} className="space-y-4 border-t pt-4">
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
                <div ref={focusOnMount} tabIndex={-1}>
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
