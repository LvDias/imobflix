import { useState } from "react";

// A sheet that opens with what was asked for. `turn` is its key: each opening starts from nothing. Next hides the page left
// behind and shows it again, so the sheet that is still open stays, and one that closed meanwhile must be able to open again.
export function useRequestedSheet<Request>() {
  const [turn, setTurn] = useState(0);
  const [open, setOpen] = useState(false);
  const [request, setRequest] = useState<Request>();
  return {
    turn,
    open,
    request,
    onOpenChange: setOpen,
    show(next: Request) {
      setRequest(() => next);
      setTurn((last) => last + 1);
      setOpen(true);
    },
    // After the sheet left the screen.
    clear() {
      setOpen(false);
      setRequest(undefined);
    },
  };
}
