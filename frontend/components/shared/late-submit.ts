import { useEffect, useState } from "react";
import { useLeavingSheet } from "./form-sheet";

// For "Salvar" clicked while a list the form needs still loads. `wait` keeps the click, which submits the form again when
// the list arrives or fails. Spread `giveUpProps` on the form: changing something, or starting to leave, drops the click.
export function useLateSubmit(form: React.RefObject<HTMLFormElement | null>, arriving: boolean) {
  const [waiting, setWaiting] = useState(false);
  const [arrived, setArrived] = useState(0);
  const leaving = useLeavingSheet();
  if (waiting && (leaving || !arriving)) {
    setWaiting(false);
    if (!leaving) setArrived(arrived + 1);
  }
  useEffect(() => {
    // The event of a click, so that whoever listens to the submit is heard again.
    if (arrived > 0) form.current?.requestSubmit();
  }, [arrived, form]);
  const giveUp = () => setWaiting(false);
  return {
    waiting,
    wait: () => setWaiting(true),
    giveUpProps: {
      onInput: giveUp,
      onClick: ({ target }: React.MouseEvent) => {
        if (target instanceof Element && target.closest("button")?.type === "button") giveUp();
      },
    },
  };
}
