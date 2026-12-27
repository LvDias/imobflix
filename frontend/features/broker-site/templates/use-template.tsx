"use client";

import { useQuery } from "@tanstack/react-query";
import { CircleCheck } from "lucide-react";
import { useEffect, useRef } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText, isStale } from "@/components/shared/failure-text";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { inDoubt } from "@/components/shared/in-doubt";
import { isStillInDoubt, sayDoubt } from "@/components/shared/lasting-notice";
import { changeNotSaved } from "@/components/shared/messages";
import { SaveFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { doubt, keyOf, maybeChanged, mySiteQuery, useChangeLook, type Choice } from "./api";

export const target = "h-11 md:h-9";

// In the preview, in the row "Modelo", under a thumbnail and after saving: always the same question.
export function UseTemplate({
  choice,
  headingRef,
  onDone,
}: {
  choice: Choice;
  headingRef: React.RefObject<HTMLElement | null>;
  onDone?: () => void;
}) {
  const { data: site, refetch } = useQuery(mySiteQuery);
  const { mutateAsync, isPending, error, reset } = useChangeLook();
  const buttonRef = useRef<HTMLButtonElement>(null);
  const isShown = useRef(false);
  useEffect(() => {
    isShown.current = true;
    return () => {
      isShown.current = false;
    };
  }, []);

  if (!site) return null;
  const isInUse = keyOf(site.look.from) === keyOf(choice);
  if (isInUse && site.own_template_state !== "changed" && !isPending && !error) {
    return (
      <p className="flex items-center gap-1.5 text-sm">
        <CircleCheck className="size-4 shrink-0 text-success" aria-hidden />
        No seu site
      </p>
    );
  }

  const change = async () => {
    if (isPending) return;
    try {
      await mutateAsync({ version: site.version, ...choice });
      // Up to date, this button leaves the screen with the focus.
      if ([document.body, buttonRef.current].includes(document.activeElement as HTMLElement)) headingRef.current?.focus();
      if (isShown.current) onDone?.();
    } catch (failure) {
      if (!(failure instanceof Error)) throw failure;
      if (isUnconfirmed(failure)) inDoubt.add(doubt);
      // Here it is said below.
      if (isShown.current) return;
      if (isUnconfirmed(failure) || isStillInDoubt(failure, doubt)) sayDoubt(doubt, maybeChanged);
      else toast.error(isStale(failure) ? changeNotSaved : failureText(failure));
    }
  };
  const button = (
    <Button className={`${target} aria-disabled:opacity-50`} aria-disabled={isPending}>
      {isPending ? "Trocando…" : isInUse ? "Atualizar o site" : "Usar no meu site"}
    </Button>
  );
  return (
    <>
      {site.state === "on" && !isPending ? (
        <ConfirmDialog
          trigger={button}
          title="Usar este modelo agora?"
          description="O seu site está no ar e muda para quem abrir a partir de agora. Seus textos e imóveis ficam iguais."
          confirmLabel="Usar agora"
          destructive={false}
          onConfirm={() => void change()}
          headingRef={headingRef}
        />
      ) : (
        <Button ref={buttonRef} className={`${target} aria-disabled:opacity-50`} aria-disabled={isPending} onClick={() => void change()}>
          {button.props.children}
        </Button>
      )}
      {error && (
        <div className="order-last basis-full">
          <SaveFailure
            error={error}
            // The try without an answer may be what changed it.
            staleText={isStillInDoubt(error, doubt) ? maybeChanged : undefined}
            unconfirmed={maybeChanged}
            keepsTyped="O modelo que você está vendo continua escolhido."
            onReload={async () => {
              await refetch({ throwOnError: true });
              reset();
              headingRef.current?.focus();
            }}
          />
        </div>
      )}
    </>
  );
}
