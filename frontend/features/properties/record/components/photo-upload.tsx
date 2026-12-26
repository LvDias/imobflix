"use client";

import { useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState } from "react";
import { FieldProblem } from "@/components/shared/field-problem";
import { useAskBeforeClosing } from "@/components/shared/form-sheet";
import { LeaveDialog, useLeaveGuard } from "@/components/shared/leave-dialog";
import { useRowNote } from "@/components/shared/record-rows";
import { scrollToProblem } from "@/components/shared/scroll-to-problem";
import { Button } from "@/components/ui/button";
import { capitalized, type PhotoAlbum } from "../api/photo-album";
import { photoTypes, usePhotoUploads, type Upload } from "../api/use-photo-uploads";

export const stopSending = ({ many }: PhotoAlbum) => ({
  title: `Parar o envio das ${many}?`,
  description: `As ${many} que ainda não chegaram não serão enviadas.`,
  leaveLabel: "Sair",
  stayLabel: "Continuar enviando",
});

// `savedCount` is undefined while the photos load.
export function PhotoUpload({ album, savedCount }: { album: PhotoAlbum; savedCount: number | undefined }) {
  const { each, help, inPlace, many, max, one } = album;
  const notSent = (count: number) => (count === 1 ? `1 ${one} não foi enviada` : `${count} ${many} não foram enviadas`);
  const toCheck = (count: number) => (count === 1 ? `Confira se 1 ${one} foi enviada` : `Confira se ${count} ${many} foram enviadas`);
  const id = useId();
  const buttonRef = useRef<HTMLButtonElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const statusRef = useRef<HTMLParagraphElement>(null);
  const shown = useRef(false);
  const [left, setLeft] = useState(0);
  const [exit, setExit] = useState<string>();
  const router = useRouter();
  const { add, cancel, dismiss, outcome, retry, uploads } = usePhotoUploads(album);
  const sending = uploads.filter(({ state }) => state !== "failed");
  const room = max - (savedCount ?? max) - sending.length;
  const full = room <= 0;
  const failed = uploads.length - sending.length;
  const unsure = uploads.filter(({ isUnsure, state }) => state === "failed" && isUnsure).length;
  const lost = failed - unsure;
  const canTryAgain = uploads.filter(({ isFinal, state }) => state === "failed" && !isFinal);
  useLeaveGuard(sending.length > 0, setExit);
  useAskBeforeClosing(sending.length > 0);
  if (exit !== undefined && sending.length === 0) setExit(undefined);

  // Once per sending, at its end: not at each photo, nor when the person comes back to the page.
  const finished = sending.length === 0 && outcome === "finished";
  useEffect(() => {
    if (!finished) shown.current = false;
    else if (!shown.current && failed + left > 0) {
      shown.current = true;
      scrollToProblem(buttonRef.current, statusRef.current);
    }
  }, [finished, failed, left]);

  let status = "";
  if (sending.length > 0) status = `Enviando. ${sending.length === 1 ? `Falta 1 ${one}` : `Faltam ${sending.length} ${many}`}.`;
  else if (outcome === "cancelled") status = `Envio cancelado. As ${many} que já chegaram ficam.`;
  else if (outcome === "finished") {
    status = `Envio terminado.${lost > 0 ? ` ${notSent(lost)}.` : ""}${unsure > 0 ? ` ${toCheck(unsure)}.` : ""}`;
  }

  useRowNote(sending.length > 0 && `Enviando ${sending.length === 1 ? `1 ${one}` : `${sending.length} ${many}`}`, true);
  useRowNote(lost + left > 0 && notSent(lost + left), true);
  useRowNote(unsure > 0 && toCheck(unsure), true);

  function choose(files: File[]) {
    if (files.length === 0) return;
    shown.current = false;
    setLeft(Math.max(0, files.length - room));
    add(files.slice(0, room));
  }

  return (
    <div className="space-y-3">
      <input
        ref={inputRef}
        type="file"
        hidden
        multiple
        accept={photoTypes.join(",")}
        aria-label={capitalized(many)}
        onChange={(event) => {
          choose([...(event.target.files ?? [])]);
          event.target.value = "";
        }}
      />
      <div className="flex flex-wrap gap-2">
        <Button
          ref={buttonRef}
          data-add-photos
          variant="outline"
          className="h-11 aria-disabled:opacity-50 md:h-9"
          aria-disabled={full}
          aria-describedby={`${id}-help`}
          onClick={() => {
            if (!full) inputRef.current?.click();
          }}
        >
          Adicionar {many}
        </Button>
        {sending.length > 0 && (
          <Button
            variant="outline"
            className="h-11 md:h-9"
            onClick={() => {
              buttonRef.current?.focus();
              cancel();
            }}
          >
            Cancelar envio
          </Button>
        )}
        {canTryAgain.length > 1 && !full && (
          <Button
            variant="outline"
            className="h-11 md:h-9"
            onClick={() => {
              buttonRef.current?.focus();
              retry(canTryAgain.slice(0, room));
            }}
          >
            Tentar todas de novo
          </Button>
        )}
      </div>
      <div id={`${id}-help`} className="space-y-1 text-sm text-muted-foreground">
        {help.map((text) => (
          <p key={text}>{text}</p>
        ))}
      </div>
      {savedCount !== undefined && savedCount >= max && (
        <p className="text-sm">{`Já são ${max} ${many} ${inPlace}. Remova alguma antes de enviar outra.`}</p>
      )}
      {left > 0 && (
        <FieldProblem>
          {`Cabem ${max} ${many} ${each}. ${notSent(left)}.`}
        </FieldProblem>
      )}
      <p ref={statusRef} role="status" className="text-sm empty:sr-only">
        {status}
      </p>
      {uploads.length > 0 && (
        <ul aria-label={`${capitalized(many)} em envio`} className="divide-y rounded-md border px-3">
          {uploads.map((upload) => (
            <UploadRow
              key={upload.action_id}
              upload={upload}
              canRetry={!full}
              onRetry={() => {
                buttonRef.current?.focus();
                retry([upload]);
              }}
              onDismiss={() => {
                buttonRef.current?.focus();
                dismiss(upload.action_id);
              }}
            />
          ))}
        </ul>
      )}
      <LeaveDialog
        open={exit !== undefined}
        onStay={() => setExit(undefined)}
        onLeave={() => {
          setExit(undefined);
          if (exit) router.push(exit);
        }}
        fallbackFocus={buttonRef}
        {...stopSending(album)}
      />
    </div>
  );
}

function UploadRow({
  upload: { file, isFinal, problem, problemWhenFull, progress, state },
  canRetry,
  onRetry,
  onDismiss,
}: {
  upload: Upload;
  canRetry: boolean;
  onRetry: () => void;
  onDismiss: () => void;
}) {
  return (
    <li className="space-y-2 py-3 text-sm">
      <p className="wrap-anywhere">{file.name}</p>
      {state === "waiting" && <p className="text-muted-foreground">Na fila</p>}
      {state === "sending" && (
        <progress aria-label={`Envio de ${file.name}`} value={progress} className="block h-2 w-full accent-primary" />
      )}
      {state === "failed" && (
        <>
          <FieldProblem>
            {/* The alert is read alone, away from its row. */}
            <span className="sr-only">{file.name}: </span>
            {canRetry ? problem : (problemWhenFull ?? problem)}
          </FieldProblem>
          <div className="flex flex-wrap gap-2">
            {!isFinal && canRetry && (
              <Button variant="outline" className="h-11 md:h-9" aria-label={`Tentar novamente ${file.name}`} onClick={onRetry}>
                Tentar novamente
              </Button>
            )}
            <Button variant="outline" className="h-11 md:h-9" aria-label={`Tirar da lista ${file.name}`} onClick={onDismiss}>
              Tirar da lista
            </Button>
          </div>
        </>
      )}
    </li>
  );
}
