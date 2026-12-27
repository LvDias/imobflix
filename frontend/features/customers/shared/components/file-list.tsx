"use client";

import { useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { useRows } from "@/components/shared/record-rows";
import { FormAlert } from "@/components/shared/form-alert";
import { saidDoubt } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { fileAddress, type CustomerFile } from "../api/use-files";
import { AskErasureButton, useAskErasure } from "./ask-erasure";
import { localDateTime, nearDay } from "./dates";
import { documentKindLabels, sizeText } from "./document-upload";
import { useFileTab } from "./use-file-tab";
import { SavedFilePreview } from "./saved-file-preview";
import { rowAfter, useRemovalLanding } from "@/components/shared/focus-next";

// Also of a property, which is nobody's to ask for the erasure of.
type ListedFile = Pick<CustomerFile, "id" | "file_name" | "size_bytes" | "created_at" | "contact_id"> & { kind: string };

type RowProps<Listed> = {
  headingRef: React.RefObject<HTMLElement | null>;
  kinds?: Record<string, string>;
  addressOf?: (id: string) => Promise<string>;
  previewOf?: (id: string, signal: AbortSignal) => Promise<File>;
  onRemove?: (id: string, file: Listed) => Promise<unknown>;
  onGone: () => Promise<unknown>;
  // Whose file it is, to ask for the erasure of one that only its sender may remove.
  nameOf?: (file: Listed) => string | undefined;
};

export function FileList<Listed extends ListedFile>({
  files,
  details,
  ...row
}: {
  files: Listed[];
  details?: (file: Listed) => React.ReactNode;
} & RowProps<Listed>) {
  if (files.length === 0) return <p className="text-sm text-muted-foreground">Nenhum arquivo.</p>;
  return (
    <>
      <ul className="divide-y">
        {files.map((file) => (
          <FileRow key={file.id} {...row} file={file} details={details?.(file)} />
        ))}
      </ul>
      <p className="text-sm text-muted-foreground">
        {row.previewOf ? "Cada abertura e cada prévia ficam registradas na auditoria." : "Cada abertura fica registrada na auditoria."}
      </p>
    </>
  );
}

function FileRow<Listed extends ListedFile>({
  file,
  details,
  headingRef,
  kinds = documentKindLabels,
  addressOf = fileAddress,
  previewOf,
  onRemove,
  onGone,
  nameOf,
}: {
  file: Listed;
  details: React.ReactNode;
} & RowProps<Listed>) {
  const { id, kind, file_name, size_bytes, created_at, contact_id } = file;
  const askErasure = useAskErasure();
  const rows = useRows();
  const name = nameOf?.(file);
  const [refusal, setRefusal] = useState<string>();
  const rowRef = useRef<HTMLLIElement>(null);
  const landingRef = useRemovalLanding();
  const { opening, open } = useFileTab(() => addressOf(id), onGone);
  const { date } = localDateTime(created_at);
  const isMissing = (error: unknown) => error instanceof ApiError && error.status === 404;

  const item = (contactId: string, contactName: string) => ({
    contact: { id: contactId, name: contactName },
    target: { document_id: id },
    documentKind: kind as CustomerFile["kind"],
  });

  async function confirmRemoval() {
    const row = rowRef.current;
    if (!row || !onRemove) return;
    landingRef.current = rowAfter(row) ?? headingRef.current;
    setRefusal(undefined);
    const key = `remove-${id}`;
    try {
      await answered(key, onRemove(id, file));
      toast.success("Arquivo removido.");
    } catch (error) {
      const next = "confira a lista de arquivos antes de repetir";
      if (saidDoubt(error, key, `o arquivo “${file_name}” foi removido`, next, { hasName: true })) return;
      if (!isMissing(error)) {
        const isRefused = error instanceof ApiError && error.detail?.code === "refused";
        if (isRefused && askErasure && name) {
          setRefusal(failureText(error));
          // A hidden alert takes no focus: the row of the files opens together with it.
          if (headingRef.current) rows?.toggle(headingRef.current.id, true);
        } else if (error instanceof Error) toast.error(failureText(error));
        return;
      }
      await onGone();
    }
  }

  return (
    <li ref={rowRef} tabIndex={-1} className="space-y-3 py-3 text-sm first:pt-0">
      <div className="flex gap-3">
        {previewOf && <SavedFilePreview load={(signal) => previewOf(id, signal)} />}
        <div className="min-w-0 space-y-1">
          <p className="font-semibold">{kinds[kind]}</p>
          <p className="wrap-anywhere">{file_name}</p>
          <p className="flex flex-wrap gap-x-3 text-muted-foreground tabular-nums">
            <span>{sizeText(size_bytes)}</span>
            <time dateTime={created_at}>{nearDay(date)}</time>
          </p>
          {details}
        </div>
      </div>
      <div className="flex flex-wrap gap-2">
        <Button
          variant="outline"
          className="h-11 aria-disabled:opacity-50 md:h-9"
          aria-disabled={opening}
          onClick={open}
        >
          {opening ? "Abrindo…" : "Abrir"}{" "}
          <span className="sr-only">{file_name} (nova aba)</span>
        </Button>
        {onRemove && (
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
        )}
      </div>
      {refusal && askErasure && name && contact_id && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>
            <p className="mb-2">{refusal}</p>
            <AskErasureButton item={item(contact_id, name)} onClick={() => askErasure(item(contact_id, name), rowRef.current)} />
          </FormAlert>
        </div>
      )}
    </li>
  );
}
