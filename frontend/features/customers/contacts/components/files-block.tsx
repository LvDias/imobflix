"use client";

import { useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { Button } from "@/components/ui/button";
import { localDateTime, nearDay } from "@/features/customers/shared/components/dates";
import { DealLink } from "@/features/customers/shared/components/deal-link";
import { DocumentUpload, documentKindLabels } from "@/features/customers/shared/components/document-upload";
import { focusNext, rowAfter } from "@/features/customers/shared/components/focus-next";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { ApiError } from "@/lib/api/client";
import { fileAddress, useContactDeals, useContactFiles, type ContactFile } from "../api/use-record";
import { RecordBlock } from "./record-block";

function sizeText(bytes: number) {
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / 1024 / 1024).toLocaleString("pt-BR", { maximumFractionDigits: 1 })} MB`;
}

export function FilesBlock({ contactId, ...section }: { id: string; title: string; contactId: string }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { query, upload, reload, remove } = useContactFiles(contactId);
  const { data: deals } = useContactDeals(contactId);
  return (
    <RecordSection {...section} headingRef={headingRef}>
      <RecordBlock query={query} headingRef={headingRef}>
        {(files) => (
          <>
            {files.length === 0 && <p className="text-sm text-muted-foreground">Nenhum arquivo.</p>}
            {files.length > 0 && (
              <>
                <ul className="divide-y">
                  {files.map((file) => (
                    <FileRow
                      key={file.id}
                      file={file}
                      propertyTitle={deals?.rows.find(({ id }) => id === file.deal_id)?.property_title}
                      headingRef={headingRef}
                      onRemove={remove}
                      onGone={reload}
                    />
                  ))}
                </ul>
                <p className="text-sm text-muted-foreground">Cada abertura fica registrada na auditoria.</p>
              </>
            )}
            <div className="border-t pt-4">
              <DocumentUpload savedCount={files.length} upload={upload} />
            </div>
          </>
        )}
      </RecordBlock>
    </RecordSection>
  );
}

function FileRow({
  file: { id, kind, file_name, size_bytes, created_at, deal_id },
  propertyTitle,
  headingRef,
  onRemove,
  onGone,
}: {
  file: ContactFile;
  propertyTitle: string | null | undefined;
  headingRef: React.RefObject<HTMLElement | null>;
  onRemove: (id: string) => Promise<unknown>;
  onGone: () => Promise<unknown>;
}) {
  const rowRef = useRef<HTMLLIElement>(null);
  const landingRef = useRef<HTMLElement>(null);
  const [opening, setOpening] = useState(false);
  const { date } = localDateTime(created_at);
  const isMissing = (error: unknown) => error instanceof ApiError && error.status === 404;

  async function open() {
    if (opening) return;
    const tab = window.open("", "_blank");
    if (tab) tab.opener = null;
    setOpening(true);
    try {
      const url = await fileAddress(id);
      if (!tab) throw new Error("The browser refused the new tab");
      tab.location.replace(url);
    } catch (error) {
      tab?.close();
      const limited = error instanceof ApiError && error.status === 429;
      toast.error(limited ? failureText(error) : "Não foi possível abrir o arquivo.");
      if (isMissing(error)) void onGone();
    } finally {
      setOpening(false);
    }
  }

  async function confirmRemoval() {
    const row = rowRef.current;
    if (!row) return;
    landingRef.current = rowAfter(row) ?? headingRef.current;
    try {
      await onRemove(id);
      toast.success("Arquivo removido.");
    } catch (error) {
      if (!isMissing(error)) {
        if (error instanceof Error) toast.error(failureText(error));
        return;
      }
      await onGone();
    }
    focusNext(row, landingRef.current);
  }

  return (
    <li ref={rowRef} tabIndex={-1} className="space-y-3 py-3 text-sm first:pt-0">
      <div className="space-y-1">
        <p className="font-semibold">{documentKindLabels[kind]}</p>
        <p className="wrap-anywhere">{file_name}</p>
        <p className="flex flex-wrap gap-x-3 text-muted-foreground tabular-nums">
          <span>{sizeText(size_bytes)}</span>
          <time dateTime={created_at}>{nearDay(date)}</time>
        </p>
        {deal_id && (
          <p>
            <DealLink deal={{ id: deal_id, property_title: propertyTitle }} />
          </p>
        )}
      </div>
      <div className="flex flex-wrap gap-2">
        <Button
          variant="outline"
          className="h-11 aria-disabled:opacity-50 md:h-9"
          aria-disabled={opening}
          onClick={() => void open()}
        >
          {opening ? "Abrindo…" : "Abrir"}{" "}
          <span className="sr-only">{file_name} (nova aba)</span>
        </Button>
        <ConfirmDialog
          trigger={
            <Button variant="outline" className="h-11 md:h-9">
              Remover{" "}<span className="sr-only">{file_name}</span>
            </Button>
          }
          title="Remover este arquivo?"
          description="Ele será apagado de vez."
          confirmLabel="Remover"
          onConfirm={() => void confirmRemoval()}
          headingRef={landingRef}
        />
      </div>
    </li>
  );
}
