"use client";

import { useMutation } from "@tanstack/react-query";
import { useId, useRef, useState } from "react";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { FieldProblem } from "@/components/shared/field-problem";
import { FormField } from "@/components/shared/form-field";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { heicDocumentRefused, isHeic } from "@/components/shared/heic";
import { OptionSelect } from "@/components/shared/option-select";
import { useRowNote } from "@/components/shared/record-rows";
import { useProblemInSight } from "@/components/shared/scroll-to-problem";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { documentKindLabels } from "./document-kinds";
import { FilePreview } from "./file-preview";

export { documentKindLabels };

export type DocumentKind = keyof typeof documentKindLabels;
export type UploadDocument<Kind = DocumentKind> = (
  document: { file: File; kind: Kind },
  options: { onProgress: (fraction: number) => void; signal: AbortSignal },
) => Promise<unknown>;

// For a closed line. Never the name nor the kind of the file: both may tell something of the person.
export const fileOnItsWay = "Enviando 1 arquivo";
export const fileNotSent = "1 arquivo não foi enviado";
// Without an answer it may have arrived, and sent again there would be two.
export const fileNote = (error: Error) => (isUnconfirmed(error) ? "Confira se o arquivo foi enviado" : fileNotSent);

const maxDocuments = 50;
const maxBytes = 20 * 1024 * 1024;
export const fileTypes = ["application/pdf", "image/jpeg", "image/png", "image/webp"];

export function sizeText(bytes: number) {
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / 1024 / 1024).toLocaleString("pt-BR", { maximumFractionDigits: 1 })} MB`;
}

export function fileProblem(file: File) {
  if (isHeic(file)) return heicDocumentRefused;
  if (file.type && !fileTypes.includes(file.type)) return "Este arquivo não é PDF, JPG, PNG ou WebP.";
  if (file.size > maxBytes) return "O arquivo passa de 20 MB. Envie uma versão menor.";
}

export function uploadFailure(error: Error) {
  // Removed, or not of this person any more: the API does not say which.
  if (error instanceof ApiError && error.status === 404) {
    return "O arquivo não foi enviado. Não encontramos o registro onde ele ficaria: pode ter saído da sua lista.";
  }
  if (isUnconfirmed(error)) return maybeDone(error, "o arquivo foi enviado", "confira a lista antes de repetir");
  const known =
    error instanceof ApiError && ([403, 422, 429].includes(error.status) || ["refused", "server_busy", "server_full"].includes(error.detail?.code ?? ""));
  return known ? failureText(error) : "O envio falhou. Tente de novo.";
}

export function DocumentUpload<Kind extends string>({
  kinds,
  savedCount,
  place = "aqui",
  upload,
  onRefused,
  children,
}: {
  kinds: Record<Kind, string>;
  savedCount: number;
  // Where the 50 are, when the API says it with other words.
  place?: string;
  upload: UploadDocument<Kind>;
  // Before it leaves the device: `upload` is not called.
  onRefused?: () => void;
  children?: React.ReactNode;
}) {
  const kindOptions = Object.entries<string>(kinds).map(([value, label]) => ({ value, label }));
  const isKind = (value: string): value is Kind => value in kinds;
  const id = useId();
  const selectRef = useRef<HTMLSelectElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const sending = useRef<AbortController>(null);
  const [kind, setKind] = useState<Kind | "">("");
  const [kindMissing, setKindMissing] = useState(false);
  const { press, showProblem } = useProblemInSight();
  const [refused, setRefused] = useState<string>();
  const [chosen, setChosen] = useState<File>();
  const [tries, setTries] = useState(0);
  const [cancelled, setCancelled] = useState(false);
  const [progress, setProgress] = useState(0);
  const { error, isPending, isSuccess, mutate, reset } = useMutation({
    mutationFn: ({ file, kind }: { file: File; kind: Kind }) => {
      const controller = new AbortController();
      sending.current = controller;
      return upload({ file, kind }, { onProgress: setProgress, signal: controller.signal });
    },
    onSuccess: () => setKind(""),
  });
  const full = savedCount >= maxDocuments;
  const problem = full
    ? `Já são 50 arquivos ${place}. Remova algum antes de enviar outro.`
    : (refused ?? (error && uploadFailure(error)));

  useRowNote(isPending ? fileOnItsWay : refused ? fileNotSent : error && fileNote(error), true);

  function start() {
    if (isPending || full) return;
    setKindMissing(!kind);
    if (!kind) return selectRef.current?.focus();
    if (buttonRef.current) press(buttonRef.current);
    inputRef.current?.click();
  }

  function choose(file: File | undefined) {
    if (!file || !kind) return;
    const problem = fileProblem(file);
    setRefused(problem);
    setChosen(problem ? undefined : file);
    setTries(tries + 1);
    setCancelled(false);
    setProgress(0);
    reset();
    if (problem) onRefused?.();
    else mutate({ file, kind });
  }

  return (
    <div className="space-y-4">
      {children}
      <FormField label="Tipo do documento" error={kindMissing && "Escolha o tipo do documento."}>
        {(control) => (
          <OptionSelect
            {...control}
            ref={selectRef}
            options={kindOptions}
            value={kind}
            disabled={isPending}
            onChange={(event) => {
              const { value } = event.target;
              setKind(isKind(value) ? value : "");
              setKindMissing(false);
            }}
          />
        )}
      </FormField>
      <input
        ref={inputRef}
        type="file"
        hidden
        accept={fileTypes.join(",")}
        aria-label="Arquivo"
        onChange={(event) => {
          choose(event.target.files?.[0]);
          event.target.value = "";
        }}
      />
      <div className="flex flex-wrap items-start gap-4 rounded-lg border bg-muted/30 p-4">
        {/* Another one for each choice: a late drawing never lands on the next file. */}
        <FilePreview key={tries} file={chosen} />
        <div className="min-w-0 flex-1 basis-40 space-y-2">
          {chosen && (
            <div className="text-sm">
              <p className="font-semibold wrap-anywhere">{chosen.name}</p>
              <p className="text-muted-foreground tabular-nums">{sizeText(chosen.size)}</p>
            </div>
          )}
          <div className="flex flex-wrap gap-2">
            <Button
              ref={buttonRef}
              variant="outline"
              type="button"
              className="h-11 aria-disabled:opacity-50 md:h-9"
              aria-disabled={isPending || full}
              aria-describedby={`${id}-help`}
              onClick={start}
            >
              Escolher arquivo
            </Button>
            {isPending && (
              <Button
                variant="outline"
                type="button"
                className="h-11 md:h-9"
                onClick={() => {
                  buttonRef.current?.focus();
                  sending.current?.abort();
                  reset();
                  setCancelled(true);
                  setChosen(undefined);
                }}
              >
                Cancelar envio
              </Button>
            )}
          </div>
          {isPending && (
            <div className="space-y-1">
              <progress aria-label="Envio do arquivo" value={progress} className="block h-2 w-full accent-primary" />
              <p aria-hidden className="text-sm tabular-nums">
                Enviando… {Math.floor(progress * 100)}%
              </p>
            </div>
          )}
          <p role="status" className="text-sm empty:sr-only">
            {isPending && <span className="sr-only">Enviando…</span>}
            {isSuccess && "Arquivo enviado."}
            {cancelled && "Envio cancelado."}
          </p>
          {problem && (
            // The same refusal again is a new alert, or nobody hears it.
            <div key={tries} ref={showProblem}>
              <FieldProblem>{problem}</FieldProblem>
            </div>
          )}
          <p id={`${id}-help`} className="text-sm text-muted-foreground">
            Escolha o tipo e depois o arquivo: o envio começa na hora. PDF, JPG, PNG ou WebP, até 20 MB.
          </p>
        </div>
      </div>
    </div>
  );
}
