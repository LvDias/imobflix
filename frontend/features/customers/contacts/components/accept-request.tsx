"use client";

import { useEffect, useEffectEvent, useRef, useState } from "react";
import { shownElement } from "@/components/shared/shown-element";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { useAllMembers } from "@/features/customers/shared/api/use-members";
import type { Origin } from "@/features/customers/shared/api/use-ownership";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { MemberNamesFailure } from "@/features/customers/shared/components/member-name";
import type { Contact } from "../api/use-contacts";
import { losesOnGiving, RequestConsequences } from "./request-consequences";

export const requestAlertId = "aviso-do-pedido";

export function AcceptRequest({
  contact,
  origin,
  brokerId,
  pending,
  accepting,
  readVersion,
  onQuestion,
  onAccept,
  onChanged,
  onUnread,
  headingRef,
}: {
  contact: Contact;
  origin: Origin;
  brokerId: string | undefined;
  pending: boolean;
  accepting: boolean;
  readVersion: () => Promise<number | undefined>;
  onQuestion: (open: boolean) => void;
  onAccept: (version: number, losesRecord: boolean) => void;
  onChanged: () => void;
  onUnread: (failure: Error) => void;
  headingRef: React.RefObject<HTMLElement | null>;
}) {
  const { data: members } = useAllMembers();
  const buttonRef = useRef<HTMLButtonElement>(null);
  const titleRef = useRef<HTMLHeadingElement>(null);
  const [open, setOpen] = useState(false);
  // The version read on opening: what is accepted is what this dialog says about it.
  const [read, setRead] = useState<number>();
  // Changes when the question opens or closes, so that a late reading does nothing to another one.
  const turn = useRef(0);
  const broker = members?.find(({ id }) => id === brokerId);
  const ready = broker !== undefined && read === contact.version;

  async function show() {
    if (pending) return;
    onQuestion(true);
    setRead(undefined);
    setOpen(true);
    const own = ++turn.current;
    try {
      const version = await readVersion();
      if (own === turn.current) setRead(version);
    } catch (error) {
      if (own !== turn.current || !(error instanceof Error)) return;
      setOpen(false);
      onQuestion(false);
      onUnread(error);
    }
  }

  const changed = open && read !== undefined && contact.version > read;
  const sayChanged = useEffectEvent(() => {
    onQuestion(false);
    onChanged();
  });
  useEffect(() => {
    if (changed) sayChanged();
  }, [changed]);

  return (
    <>
      <Button
        ref={buttonRef}
        className="h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-auto"
        aria-disabled={pending}
        onClick={() => void show()}
      >
        {accepting ? "Aceitando…" : "Aceitar"}
      </Button>
      <AlertDialog
        open={open && !changed}
        onOpenChange={(next) => {
          turn.current++;
          setOpen(next);
          onQuestion(next);
        }}
      >
        <AlertDialogContent
          className="max-h-[calc(100dvh-1rem)] overflow-y-auto"
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            (shownElement(`#${requestAlertId}`) ?? buttonRef.current ?? headingRef.current)?.focus();
          }}
        >
          <AlertDialogHeader>
            <AlertDialogTitle ref={titleRef} tabIndex={-1} className="wrap-anywhere">
              Passar o cliente para {origin.ownership === "broker" ? "a imobiliária" : (broker?.name ?? "o responsável")}?
            </AlertDialogTitle>
            <AlertDialogDescription asChild className="text-foreground">
              <div aria-live="polite" className="w-full space-y-3 text-left">
                {ready ? (
                  <>
                    <RequestConsequences origin={origin} broker={broker} />
                    <p>Para voltar atrás, só com outro pedido aceito.</p>
                  </>
                ) : (
                  <LoadingRows rows={3} />
                )}
              </div>
            </AlertDialogDescription>
          </AlertDialogHeader>
          <MemberNamesFailure focusTitle={() => titleRef.current?.focus()} />
          <AlertDialogFooter>
            <AlertDialogCancel className="h-11 md:h-9">Cancelar</AlertDialogCancel>
            <AlertDialogAction
              className="h-11 aria-disabled:opacity-50 md:h-9"
              aria-disabled={!ready}
              onClick={(event) => {
                // Still on the screen while it leaves.
                if (!open) return;
                if (ready) onAccept(contact.version, broker.is_current_user && losesOnGiving(origin, broker));
                else event.preventDefault();
              }}
            >
              Aceitar pedido
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
