"use client";

import Image from "next/image";
import { useId, useLayoutEffect, useRef, useState } from "react";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { FieldProblem } from "@/components/shared/field-problem";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { focusField } from "@/components/shared/focus-field";
import { heicRefused, isHeic } from "@/components/shared/heic";
import { useProblemInSight } from "@/components/shared/scroll-to-problem";
import { auditedNote, revealFailure } from "@/components/shared/sensitive-field";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { useRefreshProfile, useRemoveFile, useReveal, useUploadFile, type FileKind } from "../api/use-profile";

const imageTypes = ["image/jpeg", "image/png", "image/webp"];
const maxBytes = 10 * 1024 * 1024;

function fileProblem(file: File) {
  if (isHeic(file)) return heicRefused();
  if (file.type && !imageTypes.includes(file.type)) return "Este arquivo não é uma imagem JPG, PNG ou WebP.";
  if (file.size > maxBytes) return "A foto passa de 10 MB. Envie uma versão menor ou um print dela.";
}

function uploadFailure(error: Error) {
  const known = error instanceof ApiError && ([403, 422, 429].includes(error.status) || error.detail?.code === "server_full");
  if (known) return failureText(error);
  // The storage refused the file, and the profile only takes one that is stored.
  const isRefused = error instanceof ApiError && error.detail?.code === "external_service_error";
  return isUnconfirmed(error) && !isRefused
    ? maybeDone(error, "a foto foi salva", "confira a foto aqui antes de enviar de novo")
    : "O envio falhou. Tente de novo.";
}

const removalFailure = (error: Error) =>
  isUnconfirmed(error)
    ? maybeDone(error, "a foto foi removida", "veja se ela ainda aparece aqui antes de repetir")
    : failureText(error);

export function PhotoField({
  kind,
  name,
  label,
  help,
  saved,
  children,
}: {
  kind: FileKind;
  name: string;
  label: string;
  help?: string;
  saved: boolean;
  children: React.ReactNode;
}) {
  const id = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const { press, showProblem } = useProblemInSight();
  const [progress, setProgress] = useState(0);
  const [refused, setRefused] = useState<string>();
  const [tries, setTries] = useState(0);
  const upload = useUploadFile(kind);
  const removal = useRemoveFile(kind);
  const busy = upload.isPending || removal.isPending;
  const problem =
    refused ?? (upload.error ? uploadFailure(upload.error) : removal.error && removalFailure(removal.error));

  function choose(file: File | undefined) {
    if (!file) return;
    const problem = fileProblem(file);
    setRefused(problem);
    setTries(tries + 1);
    setProgress(0);
    upload.reset();
    removal.reset();
    if (!problem) upload.mutate({ file, onProgress: setProgress });
  }

  return (
    <div role="group" aria-labelledby={id} className="space-y-2">
      <p id={id} className="text-sm font-semibold">
        {label}
      </p>
      {saved && children}
      <input
        ref={inputRef}
        type="file"
        hidden
        accept={imageTypes.join(",")}
        aria-label={label}
        onChange={(event) => {
          choose(event.target.files?.[0]);
          event.target.value = "";
        }}
      />
      <div className="flex flex-wrap gap-2">
        <Button
          variant="outline"
          type="button"
          name={name}
          aria-describedby={`${id}-help`}
          aria-disabled={busy}
          className="h-11 aria-disabled:opacity-50 md:h-9"
          onClick={(event) => {
            if (busy) return;
            press(event.currentTarget);
            inputRef.current?.click();
          }}
        >
          {saved ? "Trocar foto" : "Escolher foto"}
        </Button>
        {saved && (
          <Button
            variant="outline"
            type="button"
            aria-disabled={busy}
            className="h-11 aria-disabled:opacity-50 md:h-9"
            onClick={(event) => {
              if (busy) return;
              press(event.currentTarget);
              const { form } = event.currentTarget;
              setRefused(undefined);
              upload.reset();
              removal.mutate(undefined, { onSuccess: () => focusField(form, name) });
            }}
          >
            {removal.isPending ? "Removendo…" : "Remover"}
            {" "}<span className="sr-only">{label}</span>
          </Button>
        )}
      </div>
      {upload.isPending && (
        <div className="space-y-1">
          <progress aria-label={`Envio: ${label}`} value={progress} className="block h-2 w-full accent-primary" />
          <p aria-hidden className="text-sm tabular-nums">
            Enviando… {Math.floor(progress * 100)}%
          </p>
        </div>
      )}
      <p role="status" className="text-sm empty:sr-only">
        {upload.isPending && <span className="sr-only">Enviando…</span>}
        {upload.isSuccess && saved && "Foto salva."}
        {removal.isSuccess && "Foto removida."}
      </p>
      {problem && (
        // The same refusal again is a new alert, or nobody hears it.
        <div key={tries} ref={showProblem}>
          <FieldProblem>{problem}</FieldProblem>
        </div>
      )}
      <p id={`${id}-help`} className="text-sm text-muted-foreground">
        {help} JPG, PNG ou WebP, até 10 MB.
      </p>
    </div>
  );
}

function SignedImage({
  url,
  alt,
  size,
  className,
  onLoad,
  onError,
}: {
  url: string;
  alt: string;
  size: number;
  className: string;
  onLoad?: () => void;
  onError: () => void;
}) {
  return (
    <Image
      unoptimized
      src={url}
      alt={alt}
      width={size}
      height={size}
      referrerPolicy="no-referrer"
      className={className}
      onLoad={onLoad}
      onError={onError}
    />
  );
}

export function PublicPhoto({ url }: { url: string }) {
  const refresh = useRefreshProfile();
  const renewed = useRef(false);
  return (
    <SignedImage
      url={url}
      alt="Sua foto de perfil"
      size={96}
      className="size-24 rounded-full border object-cover text-xs"
      onLoad={() => {
        renewed.current = false;
      }}
      onError={() => {
        if (renewed.current) return;
        renewed.current = true;
        void refresh();
      }}
    />
  );
}

export function PrivatePhoto() {
  const { data: url, error, isPending, mutate, reset } = useReveal();
  const [shownUrl, setShownUrl] = useState<string>();
  const [failed, setFailed] = useState(false);
  if (url && url !== shownUrl) setShownUrl(url);

  useLayoutEffect(
    () => () => {
      setFailed(false);
      setShownUrl(undefined);
      reset();
    },
    [reset],
  );

  return (
    <div className="space-y-2">
      {shownUrl && (
        <SignedImage
          url={shownUrl}
          alt="Sua carteira do CRECI"
          size={480}
          className="h-auto max-h-96 w-full max-w-sm rounded-md border object-contain"
          onError={() => {
            setFailed(true);
            setShownUrl(undefined);
            reset();
          }}
        />
      )}
      <Button
        variant="outline"
        type="button"
        aria-disabled={isPending}
        className="h-11 aria-disabled:opacity-50 md:h-9"
        onClick={() => {
          if (isPending) return;
          setFailed(false);
          if (shownUrl) {
            setShownUrl(undefined);
            reset();
          } else mutate("creci_card");
        }}
      >
        {shownUrl ? "Ocultar foto" : "Ver foto"}
      </Button>
      {(error || failed) && <FieldProblem>{revealFailure(error)}</FieldProblem>}
      <p className="text-sm text-muted-foreground">{auditedNote}</p>
    </div>
  );
}
