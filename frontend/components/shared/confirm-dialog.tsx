"use client";

import { useRef } from "react";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from "@/components/ui/alert-dialog";

// For what takes the focus after the question: its answer may come while the question is still leaving, and then the
// question gives the focus back over it. `closed` is called when the person confirms.
export function useWhenClosed() {
  const resolve = useRef<() => void>(undefined);
  return {
    closed: () =>
      new Promise<void>((done) => {
        resolve.current = done;
      }),
    onClosed: () => void setTimeout(() => resolve.current?.()),
  };
}

export function ConfirmDialog({
  trigger,
  title,
  description,
  confirmLabel,
  cancelLabel = "Cancelar",
  destructive = true,
  onConfirm,
  onClosed,
  onOpenChange,
  headingRef,
  children,
}: {
  trigger: React.ReactElement;
  title: string;
  description: string;
  confirmLabel: string;
  cancelLabel?: string;
  destructive?: boolean;
  onConfirm: () => void;
  onClosed?: () => void;
  onOpenChange?: (open: boolean) => void;
  headingRef: React.RefObject<HTMLElement | null>;
  children?: React.ReactNode;
}) {
  const triggerRef = useRef<HTMLButtonElement>(null);
  // The question stays on the screen while it leaves, and a second press would confirm again, or after "Cancelar". Not inert,
  // as a sheet is: the focus stays in it until it is gone, and the pages count on that.
  const isOpen = useRef(false);
  return (
    <AlertDialog
      onOpenChange={(open) => {
        isOpen.current = open;
        onOpenChange?.(open);
      }}
    >
      <AlertDialogTrigger
        asChild
        ref={triggerRef}
        // Whoever waits would ask, and then do nothing with the answer.
        onClick={(event) => {
          if (event.currentTarget.getAttribute("aria-disabled") === "true") event.preventDefault();
        }}
      >
        {trigger}
      </AlertDialogTrigger>
      <AlertDialogContent
        className="max-h-[calc(100dvh-1rem)] overflow-y-auto"
        onCloseAutoFocus={(event) => {
          onClosed?.();
          if (triggerRef.current?.isConnected) return;
          event.preventDefault();
          headingRef.current?.focus();
        }}
      >
        <AlertDialogHeader>
          <AlertDialogTitle className="wrap-anywhere">{title}</AlertDialogTitle>
          <AlertDialogDescription className="whitespace-pre-line wrap-anywhere">{description}</AlertDialogDescription>
        </AlertDialogHeader>
        {children}
        <AlertDialogFooter>
          <AlertDialogCancel className="h-11 md:h-9">{cancelLabel}</AlertDialogCancel>
          <AlertDialogAction
            variant={destructive ? "destructive" : "default"}
            className="h-11 md:h-9"
            onClick={() => {
              if (isOpen.current) onConfirm();
            }}
          >
            {confirmLabel}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
