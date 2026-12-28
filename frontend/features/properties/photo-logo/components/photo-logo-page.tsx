"use client";

import { House, Images } from "lucide-react";
import { useId, useRef, useState } from "react";
import { ConfirmDialog, useWhenClosed } from "@/components/shared/confirm-dialog";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, maybeDone, retryAdvice } from "@/components/shared/failure-text";
import { FieldProblem } from "@/components/shared/field-problem";
import { focusNext } from "@/components/shared/focus-next";
import { useLateFailure } from "@/components/shared/form-sheet";
import { heicRefused, isHeic } from "@/components/shared/heic";
import { LoadFailure } from "@/components/shared/load-failure";
import { LoadingRows } from "@/components/shared/loading-rows";
import { PageHeader } from "@/components/shared/page-header";
import { SaveFailure } from "@/components/shared/save-failure";
import { useProblemInSight } from "@/components/shared/scroll-to-problem";
import { SettingsBackLink } from "@/components/shared/settings-back-link";
import { SettingsRow } from "@/components/shared/settings-list";
import { shownTitle } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { ApiError } from "@/lib/api/client";
import { usePhotoLogo, useReadLogoAgain, useRemoveLogo, useSaveLogo, useSeesPhotoLogo, type PhotoLogo } from "../api/use-photo-logo";

const title = "Logo nas fotos";
const imageTypes = ["image/jpeg", "image/png", "image/webp"];
const maxBytes = 5 * 1024 * 1024;
const button = "h-11 aria-disabled:opacity-50 md:h-9";
// The gray of a photo in the shade: a white logo and a black one are both seen on it, in the light and in the dark theme.
const photoGray = "bg-muted-foreground/70";

function fileProblem(file: File) {
  if (isHeic(file)) return heicRefused("Logos", "logo");
  if (file.type && !imageTypes.includes(file.type)) return "Este arquivo não é uma imagem JPG, PNG ou WebP.";
  if (file.size > maxBytes) return "A logo passa de 5 MB. Envie uma versão menor.";
}

export function PhotoLogoSettingsRow() {
  if (!useSeesPhotoLogo()) return null;
  return (
    <SettingsRow
      label={title}
      href="/configuracoes/logo-nas-fotos"
      icon={Images}
      description="A logo da conta nas fotos dos imóveis."
    />
  );
}

export function PhotoLogoPage() {
  const { data, error, isFetching, isLoadingError, isPending, isRefetchError, refetch } = usePhotoLogo();
  return (
    <div className="max-w-2xl space-y-6">
      <PageHeader title={title} before={<SettingsBackLink />} />
      {isPending && <LoadingRows />}
      {isLoadingError && (
        <ErrorState
          description={retryAdvice(error)}
          retrying={isFetching}
          onRetry={() => {
            shownTitle()?.focus();
            void refetch();
          }}
        />
      )}
      {isRefetchError && (
        <LoadFailure retrying={isFetching} onRetry={() => void refetch()}>
          Não foi possível atualizar.
        </LoadFailure>
      )}
      {data && <LogoCard logo={data} />}
    </div>
  );
}

// `version` is of the logo that was on the screen when the person chose.
type Picked = { file: File; url: string; version: number };

function LogoCard({ logo }: { logo: PhotoLogo }) {
  const { can_change, logo_url, photos_failed, photos_total, photos_waiting, version } = logo;
  const id = useId();
  const actionsRef = useRef<HTMLDivElement>(null);
  const chooseRef = useRef<HTMLButtonElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const { press, showProblem } = useProblemInSight();
  const [chosen, setChosen] = useState<Picked>();
  const [refused, setRefused] = useState<string>();
  const [tries, setTries] = useState(0);
  const [progress, setProgress] = useState(0);
  const [done, setDone] = useState("");
  const save = useSaveLogo();
  const removal = useRemoveLogo();
  const readLogoAgain = useReadLogoAgain();
  const { closed, onClosed } = useWhenClosed();
  const saidLate = useLateFailure(undefined, { name: title, recordId: "photo-logo" });
  const picked = can_change ? chosen : undefined;
  const busy = save.isPending || removal.isPending;
  const failure = save.error ?? removal.error;
  const isFileRefused = failure instanceof ApiError && failure.status === 422;
  const problem = refused ?? (isFileRefused ? failureText(failure) : undefined);

  function startOver() {
    setRefused(undefined);
    setDone("");
    save.reset();
    removal.reset();
  }

  // An address left by who goes away with a logo not saved lasts until the document closes: Next may show this page again.
  function pick(next: Picked | undefined) {
    if (chosen && chosen.url !== next?.url) URL.revokeObjectURL(chosen.url);
    setChosen(next);
  }

  function choose(file: File | undefined) {
    if (!file || busy) return;
    startOver();
    const problem = fileProblem(file);
    setRefused(problem);
    setTries(tries + 1);
    if (problem) return;
    pick({ file, url: URL.createObjectURL(file), version });
    setDone("O exemplo mostra a logo escolhida. Ela ainda não foi salva.");
  }

  async function run(write: Promise<unknown>, text: string) {
    try {
      await write;
    } catch (error) {
      saidLate(error);
      return;
    }
    saidLate.answered();
    pick(undefined);
    setDone(text);
    focusNext(actionsRef.current, chooseRef.current);
  }

  async function reload() {
    const read = await readLogoAgain();
    if (chosen && read) setChosen({ ...chosen, version: read.version });
    startOver();
    chooseRef.current?.focus();
  }

  return (
    <Card className="gap-4 p-4">
      <div className="space-y-1 text-sm text-muted-foreground">
        <p>
          A logo aparece nas fotos dos imóveis e empreendimentos, novas e antigas. Se ela mudar, as fotos antigas mudam
          sozinhas. As fotos originais ficam guardadas.
        </p>
        <p>As plantas não recebem a logo.</p>
      </div>
      <div className="space-y-2">
        <h2 className="text-sm font-semibold">Logo atual</h2>
        {logo_url ? (
          // The browser asks the storage directly: the image cache of Next would keep a copy.
          // eslint-disable-next-line @next/next/no-img-element
          <img
            src={logo_url}
            alt="Logo atual da conta"
            referrerPolicy="no-referrer"
            className={`h-16 w-32 rounded-md object-contain p-2 ${photoGray}`}
          />
        ) : (
          <p className="text-sm">Nenhuma logo ainda.</p>
        )}
      </div>
      <Example url={picked?.url ?? logo_url} isPicked={Boolean(picked)} />
      {photos_waiting > 0 && (
        <p className="text-sm text-muted-foreground">
          {`Atualizando as fotos: ${photos_waiting === 1 ? "falta" : "faltam"} ${photos_waiting} de ${photos_total}.`}
        </p>
      )}
      {photos_failed > 0 && (
        <p className="text-sm text-muted-foreground">
          {photos_failed === 1
            ? "1 foto não pôde ser atualizada e continua como estava."
            : `${photos_failed} fotos não puderam ser atualizadas e continuam como estavam.`}
        </p>
      )}
      {can_change ? (
        <div ref={actionsRef} className="space-y-2">
          <input
            ref={inputRef}
            type="file"
            hidden
            accept={imageTypes.join(",")}
            aria-label="Arquivo da logo"
            onChange={(event) => {
              choose(event.target.files?.[0]);
              event.target.value = "";
            }}
          />
          <div className="flex flex-wrap gap-2">
            {picked && (
              <Button
                className={button}
                aria-disabled={busy}
                onClick={(event) => {
                  if (busy) return;
                  press(event.currentTarget);
                  startOver();
                  setProgress(0);
                  void run(save.mutateAsync({ ...picked, onProgress: setProgress }), "Logo salva.");
                }}
              >
                {save.isPending ? "Salvando…" : "Salvar"}
              </Button>
            )}
            <Button
              ref={chooseRef}
              variant="outline"
              className={button}
              aria-disabled={busy}
              aria-describedby={`${id}-help`}
              onClick={(event) => {
                if (busy) return;
                press(event.currentTarget);
                inputRef.current?.click();
              }}
            >
              {picked ? (
                "Escolher outra"
              ) : logo_url ? (
                <>
                  Trocar <span className="sr-only">logo</span>
                </>
              ) : (
                "Escolher logo"
              )}
            </Button>
            {picked && (
              <Button
                variant="outline"
                className={button}
                aria-disabled={busy}
                onClick={() => {
                  if (busy) return;
                  startOver();
                  pick(undefined);
                  chooseRef.current?.focus();
                }}
              >
                Cancelar
              </Button>
            )}
            {!picked && logo_url && (
              <ConfirmDialog
                trigger={
                  <Button variant="outline" className={button} aria-disabled={busy}>
                    {removal.isPending ? "Removendo…" : "Remover logo"}
                  </Button>
                }
                title="Remover a logo?"
                description="Ela sai das fotos, novas e antigas. As fotos originais continuam guardadas."
                confirmLabel="Remover logo"
                // The answer takes this question away. While it is still leaving, the focus would be lost with it.
                onConfirm={() => {
                  startOver();
                  void run(closed().then(() => removal.mutateAsync(version)), "Logo removida.");
                }}
                onClosed={onClosed}
                headingRef={chooseRef}
              />
            )}
          </div>
          <p id={`${id}-help`} className="text-sm text-muted-foreground">
            JPG, PNG ou WebP, até 5 MB. Prefira um PNG com fundo transparente e pelo menos 500 pixels de largura.
          </p>
          {save.isPending && <progress aria-label="Envio da logo" value={progress} className="block h-2 w-full accent-primary" />}
        </div>
      ) : (
        <p className="text-sm text-muted-foreground">Só o titular e os administradores mudam a logo.</p>
      )}
      <p role="status" className="text-sm empty:sr-only">
        {done}
      </p>
      {problem && (
        // The same refusal again is a new alert, or nobody hears it.
        <div key={`${tries}-${save.submittedAt}`} ref={showProblem}>
          <FieldProblem>{problem}</FieldProblem>
        </div>
      )}
      {failure && !isFileRefused && (
        <SaveFailure
          key={`${save.submittedAt}-${removal.submittedAt}`}
          error={failure}
          unconfirmed={
            save.error
              ? maybeDone(failure, "a logo foi salva", "confira a logo atual antes de salvar de novo")
              : maybeDone(failure, "a logo foi removida", "confira a logo atual antes de repetir")
          }
          onReload={reload}
          keepsTyped={picked ? "A logo que você escolheu continua aqui." : "Confira a logo antes de remover."}
        />
      )}
    </Card>
  );
}

// The place and the size are the ones that the API uses in the photos. The margin is of the width on both sides, as a margin in % is in CSS.
const mark = "absolute right-0 bottom-0 m-[3%] h-[14%] w-[22%]";
// The API never enlarges a small logo. The example stands for the largest photo that it makes.
const largest = { width: 1920, height: 1440 };

function Example({ url, isPicked }: { url?: string | null; isPicked: boolean }) {
  const [size, setSize] = useState<{ url: string; maxWidth: string; maxHeight: string }>();
  const label = url
    ? `Foto de exemplo com a logo ${isPicked ? "escolhida" : "atual"} no canto de baixo, à direita`
    : "Foto de exemplo com o lugar da logo marcado no canto de baixo, à direita";
  return (
    <div className="space-y-2">
      <h2 className="text-sm font-semibold">Como fica na foto</h2>
      <div role="img" aria-label={label} className={`relative aspect-4/3 w-full max-w-xs overflow-hidden rounded-md ${photoGray}`}>
        <House aria-hidden strokeWidth={1} className="absolute inset-0 m-auto size-1/2 text-background/60" />
        {url ? (
          // eslint-disable-next-line @next/next/no-img-element
          <img
            // One element for each logo: in the same one, the next could get the size of the one before.
            key={url}
            src={url}
            alt=""
            referrerPolicy="no-referrer"
            className={`${mark} object-contain object-[right_bottom] opacity-85`}
            style={size?.url === url ? { maxWidth: size.maxWidth, maxHeight: size.maxHeight } : undefined}
            onLoad={({ currentTarget: { naturalWidth, naturalHeight } }) =>
              setSize({
                url,
                maxWidth: `${(100 * naturalWidth) / largest.width}%`,
                maxHeight: `${(100 * naturalHeight) / largest.height}%`,
              })
            }
          />
        ) : (
          <div className={`${mark} border border-dashed border-background`} />
        )}
      </div>
    </div>
  );
}
