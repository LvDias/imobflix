"use client";

import { useEffectEvent, useLayoutEffect, useRef } from "react";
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
import { holdBrowser } from "./hold-browser";

export function useLeaveGuard(dirty: boolean, onLeave: (path: string) => void) {
  const leave = useEffectEvent(onLeave);
  // Before the browser gives the next click or key, which could be the one that leaves.
  useLayoutEffect(() => {
    if (!dirty) return;
    const holdLink = (event: MouseEvent) => {
      const link = event.target instanceof Element ? event.target.closest("a") : null;
      if (!link || link.target || link.origin !== window.location.origin) return;
      if (link.pathname === window.location.pathname) return;
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      event.preventDefault();
      leave(link.pathname + link.search);
    };
    window.addEventListener("click", holdLink, true);
    const release = holdBrowser();
    return () => {
      window.removeEventListener("click", holdLink, true);
      release();
    };
  }, [dirty]);
}

export function LeaveDialog({
  open,
  onStay,
  onLeave,
  fallbackFocus,
  returnFocus,
  title,
  description,
  leaveLabel,
  stayLabel = "Continuar editando",
  staysAfterLeaving = false,
  onClosed,
}: {
  open: boolean;
  onStay: () => void;
  onLeave: () => void;
  fallbackFocus: React.RefObject<HTMLElement | null>;
  // Where staying leads, when it is not where the person came from.
  returnFocus?: React.RefObject<HTMLElement | null>;
  title: string;
  description: string;
  leaveLabel: string;
  stayLabel?: string;
  // What is around stays on the screen for a while: the focus goes back also after leaving.
  staysAfterLeaving?: boolean;
  onClosed?: () => void;
}) {
  const cameFrom = useRef<Element | null>(null);
  const leaving = useRef(false);
  return (
    <AlertDialog open={open} onOpenChange={(next) => !next && !leaving.current && onStay()}>
      <AlertDialogContent
        onOpenAutoFocus={() => {
          leaving.current = false;
          cameFrom.current = returnFocus?.current ?? document.activeElement;
        }}
        onCloseAutoFocus={(event) => {
          onClosed?.();
          event.preventDefault();
          if (leaving.current && !staysAfterLeaving) return;
          const previous = cameFrom.current;
          if (previous instanceof HTMLElement && previous.isConnected && previous !== document.body) previous.focus();
          else fallbackFocus.current?.focus();
        }}
      >
        <AlertDialogHeader>
          <AlertDialogTitle>{title}</AlertDialogTitle>
          <AlertDialogDescription>{description}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel className="h-11 md:h-9">{stayLabel}</AlertDialogCancel>
          <AlertDialogAction
            variant="destructive"
            className="h-11 md:h-9"
            onClick={() => {
              // Still on the screen while it leaves.
              if (!open) return;
              leaving.current = true;
              onLeave();
            }}
          >
            {leaveLabel}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
