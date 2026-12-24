"use client";

import { useId, useRef, useState } from "react";
import { FieldProblem } from "@/components/shared/field-problem";
import { Button } from "@/components/ui/button";
import { maxPhotos, photoTypes, usePhotoUploads, type Upload } from "../api/use-photo-uploads";

// `savedCount` is undefined while the photos load.
export function PhotoUpload({ propertyId, savedCount }: { propertyId: string; savedCount: number | undefined }) {
  const id = useId();
  const buttonRef = useRef<HTMLButtonElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const [left, setLeft] = useState(0);
  const [status, setStatus] = useState("");
  const { add, cancel, dismiss, retry, uploads } = usePhotoUploads(propertyId);
  const sending = uploads.filter(({ state }) => state !== "failed");
  const room = maxPhotos - (savedCount ?? maxPhotos) - sending.length;
  const full = room <= 0;

  function choose(files: File[]) {
    if (files.length === 0) return;
    setLeft(Math.max(0, files.length - room));
    setStatus("");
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
        aria-label="Fotos"
        onChange={(event) => {
          choose([...(event.target.files ?? [])]);
          event.target.value = "";
        }}
      />
      <div className="flex flex-wrap gap-2">
        <Button
          ref={buttonRef}
          variant="outline"
          className="h-11 aria-disabled:opacity-50 md:h-9"
          aria-disabled={full}
          aria-describedby={`${id}-help`}
          onClick={() => {
            if (!full) inputRef.current?.click();
          }}
        >
          Adicionar fotos
        </Button>
        {sending.length > 0 && (
          <Button
            variant="outline"
            className="h-11 md:h-9"
            onClick={() => {
              buttonRef.current?.focus();
              cancel();
              setStatus("Envio cancelado. As fotos que já chegaram ficam.");
            }}
          >
            Cancelar envio
          </Button>
        )}
      </div>
      <div id={`${id}-help`} className="space-y-1 text-sm text-muted-foreground">
        <p>Evite fotos com pessoas, placas de carro ou documentos.</p>
        <p>JPG, PNG ou WebP, até 20 MB cada. Até {maxPhotos} fotos por imóvel. A primeira é a capa.</p>
      </div>
      {savedCount !== undefined && savedCount >= maxPhotos && (
        <p className="text-sm">Já são {maxPhotos} fotos neste imóvel. Remova alguma antes de enviar outra.</p>
      )}
      {left > 0 && (
        <FieldProblem>
          {`Cabem ${maxPhotos} fotos por imóvel. ${left === 1 ? "1 foto não foi enviada" : `${left} fotos não foram enviadas`}.`}
        </FieldProblem>
      )}
      <p role="status" className="text-sm empty:sr-only">
        {sending.length > 0 ? `Enviando. ${sending.length === 1 ? "Falta 1 foto" : `Faltam ${sending.length} fotos`}.` : status}
      </p>
      {uploads.length > 0 && (
        <ul aria-label="Fotos em envio" className="divide-y rounded-md border px-3">
          {uploads.map((upload) => (
            <UploadRow
              key={upload.action_id}
              upload={upload}
              canRetry={!full}
              onRetry={() => {
                buttonRef.current?.focus();
                retry(upload);
              }}
              onDismiss={() => {
                buttonRef.current?.focus();
                dismiss(upload.action_id);
              }}
            />
          ))}
        </ul>
      )}
    </div>
  );
}

function UploadRow({
  upload: { file, isFinal, problem, progress, state },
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
          <FieldProblem>{problem}</FieldProblem>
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
