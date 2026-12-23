"use client";

import { useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { fileAddress, type CustomerFile } from "../api/use-files";
import { localDateTime, nearDay } from "./dates";
import { documentKindLabels } from "./document-upload";
import { rowAfter, useRemovalLanding } from "@/components/shared/focus-next";

function sizeText(bytes: number) {
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / 1024 / 1024).toLocaleString("pt-BR", { maximumFractionDigits: 1 })} MB`;
}

export function FileList({
  files,
  details,
  ...row
}: {
  files: CustomerFile[];
  details?: (file: CustomerFile) => React.ReactNode;
  headingRef: React.RefObject<HTMLElement | null>;
  onRemove?: (id: string) => Promise<unknown>;
  onGone: () => Promise<unknown>;
}) {
  if (files.length === 0) return <p className="text-sm text-muted-foreground">Nenhum arquivo.</p>;
  return (
    <>
      <ul className="divide-y">
        {files.map((file) => (
          <FileRow key={file.id} {...row} file={file} details={details?.(file)} />
        ))}
      </ul>
      <p className="text-sm text-muted-foreground">Cada abertura fica registrada na auditoria.</p>
    </>
  );
}

function FileRow({
  file: { id, kind, file_name, size_bytes, created_at },
  details,
  headingRef,
  onRemove,
  onGone,
}: {
  file: CustomerFile;
  details: React.ReactNode;
  headingRef: React.RefObject<HTMLElement | null>;
  onRemove?: (id: string) => Promise<unknown>;
  onGone: () => Promise<unknown>;
}) {
  const rowRef = useRef<HTMLLIElement>(null);
  const landingRef = useRemovalLanding();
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
    if (!row || !onRemove) return;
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
        {details}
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
    </li>
  );
}
