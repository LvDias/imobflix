import { useRef, useState } from "react";
import { cn } from "cn";
import { focusOnMount } from "@/components/shared/failure-text";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { FormAlert } from "@/components/shared/form-alert";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet";
import { api, ApiError } from "@/lib/api/client";
import type { CreciCase } from "../api/use-checks";
import { useMemoryPhoto } from "../api/use-memory-photo";
import { isOfTheArea, useArea } from "./area-context";
import { caseChanged, hasStatus, tooMany } from "./check-texts";

const unreadable = "Esta foto não abre. Você pode recusar com “Não conseguimos ler a foto da carteira”.";

function failureOf(error: unknown) {
  if (!(error instanceof ApiError)) return "A foto não abriu, e a tentativa pode ter ficado registrada. Verifique sua conexão e tente de novo.";
  switch (error.status) {
    case 409:
      return caseChanged;
    case 422:
      return unreadable;
    case 429:
      return tooMany("Muitas fotos abertas em pouco tempo", error);
    case 502:
      return "A foto não abriu, e a tentativa ficou registrada. Tente de novo.";
    default:
      return "A foto não abriu, e a tentativa pode ter ficado registrada. Tente de novo.";
  }
}

export function CardSection({
  title,
  check,
  onSeen,
  onReload,
}: {
  title: string;
  check: CreciCase;
  onSeen: () => void;
  onReload: () => Promise<unknown>;
}) {
  const { ask } = useArea();
  const { address, read, drop } = useMemoryPhoto();
  const [isOpening, setIsOpening] = useState(false);
  const [failure, setFailure] = useState<{ text: string; isChanged: boolean }>();
  const afterRedraw = useAfterRedraw();
  const buttonRef = useRef<HTMLButtonElement>(null);

  async function open() {
    if (isOpening) return;
    setFailure(undefined);
    setIsOpening(true);
    try {
      const params = { path: { user_id: check.user_id } };
      await read((signal) =>
        ask(() => api.POST("/api/platform/creci-checks/{user_id}/card-views", { params, parseAs: "blob", signal })),
      );
    } catch (error) {
      if (!isOfTheArea(error)) setFailure({ text: failureOf(error), isChanged: hasStatus(error, 409) });
    } finally {
      setIsOpening(false);
    }
  }

  const photo = (className: string, focuses = false) => (
    // eslint-disable-next-line @next/next/no-img-element
    <img
      ref={focuses ? focusOnMount : undefined}
      tabIndex={focuses ? -1 : undefined}
      src={address}
      alt={`Carteira enviada por ${check.full_name}`}
      className={cn("rounded-md border print:hidden", className)}
      onLoad={onSeen}
      onError={() => {
        drop();
        setFailure({ text: unreadable, isChanged: false });
      }}
    />
  );

  return (
    <section className="space-y-4">
      <h2 className="text-lg font-semibold">{title}</h2>
      {address ? (
        <>
          {photo("h-auto max-w-full", true)}
          <div className="flex flex-col gap-2 md:flex-row">
            <Sheet>
              <SheetTrigger asChild>
                <Button variant="outline" className="h-11">
                  Ampliar
                </Button>
              </SheetTrigger>
              <SheetContent side="bottom" className="h-dvh gap-0" aria-describedby={undefined}>
                <SheetHeader className="pr-14">
                  <SheetTitle>Foto da carteira</SheetTitle>
                </SheetHeader>
                <div
                  role="region"
                  aria-label="Foto ampliada"
                  tabIndex={0}
                  className="min-h-0 flex-1 overflow-auto p-4 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
                >
                  {photo("w-[200%] max-w-none md:w-[150%]")}
                </div>
              </SheetContent>
            </Sheet>
            <Button
              variant="outline"
              className="h-11"
              onClick={() => {
                drop();
                afterRedraw(() => buttonRef.current?.focus());
              }}
            >
              Fechar a foto
            </Button>
          </div>
        </>
      ) : (
        <>
          <p className="text-sm">
            A foto só aparece quando você abrir. A abertura fica registrada, e {check.full_name} vê a data.
          </p>
          {failure && (
            <FormAlert>
              <p>{failure.text}</p>
              {failure.isChanged && (
                <Button variant="outline" className="mt-2 h-11 text-foreground md:h-9" onClick={() => void onReload()}>
                  Recarregar
                </Button>
              )}
            </FormAlert>
          )}
          <Button ref={buttonRef} variant="outline" className="h-11" aria-disabled={isOpening} onClick={() => void open()}>
            {isOpening ? "Abrindo…" : "Abrir a foto da carteira"}
          </Button>
        </>
      )}
    </section>
  );
}
