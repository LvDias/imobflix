import { useRef, useState } from "react";

type Target = () => HTMLElement | null;

export function useSheet(headingRef: React.RefObject<HTMLElement | null>) {
  const [open, setOpen] = useState(false);
  const target = useRef<Target>(() => null);
  return {
    show(opener: HTMLElement) {
      target.current = () => (opener.isConnected ? opener : null);
      setOpen(true);
    },
    landOn(next: Target) {
      target.current = next;
    },
    sheet: {
      open,
      onOpenChange: setOpen,
      onCloseAutoFocus(event: Event) {
        event.preventDefault();
        (target.current() ?? headingRef.current)?.focus();
      },
    },
  };
}

export type SheetControl = ReturnType<typeof useSheet>;
