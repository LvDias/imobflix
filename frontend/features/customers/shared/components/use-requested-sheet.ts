import { useState } from "react";

// A sheet that opens with what was asked for. `turn` is its key: each opening starts from nothing. Next hides the page left
// behind and shows it again, so the sheet that is still open stays, and one that closed meanwhile must be able to open again.
// An answer that arrives late, or the end of an earlier sheet, never touches the one opened after it.
export function useRequestedSheet<Request>() {
  const [state, setState] = useState<{ turn: number; open: boolean; request?: Request }>({ turn: 0, open: false });
  const change = (next: { open: boolean; request?: Request }) =>
    setState((now) => (now.turn === state.turn ? { ...now, ...next } : now));
  return {
    ...state,
    onOpenChange: (open: boolean) => change({ open }),
    show: (request: Request) => setState(({ turn }) => ({ turn: turn + 1, open: true, request })),
    // After the sheet left the screen.
    clear: () => change({ open: false, request: undefined }),
  };
}
