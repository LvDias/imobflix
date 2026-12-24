import { useEffect, useRef, useState } from "react";
import { useLeavingSheet } from "./form-sheet";

// For "Salvar" clicked while a list the form needs still loads. `wait` keeps the click, which submits the form again when
// the list arrives or fails. Spread `giveUpProps` on the form: changing something, or starting to leave, drops the click.
// So does leaving the page, which Next hides and may show again with the same state: that runs the effects once more.
export function useLateSubmit(form: React.RefObject<HTMLFormElement | null>, arriving: boolean) {
  const [waiting, setWaiting] = useState(false);
  const [arrived, setArrived] = useState(0);
  const shown = useRef(false);
  const clicked = useRef(false);
  const leaving = useLeavingSheet();
  if (waiting && (leaving || !arriving)) {
    setWaiting(false);
    if (!leaving) setArrived(arrived + 1);
  }
  useEffect(() => {
    shown.current = true;
    return () => {
      shown.current = false;
      clicked.current = false;
      setWaiting(false);
    };
  }, []);
  useEffect(() => {
    if (arrived === 0 || !clicked.current) return;
    clicked.current = false;
    // The event of a click, so that whoever listens to the submit is heard again.
    form.current?.requestSubmit();
  }, [arrived, form]);
  const giveUp = () => setWaiting(false);
  return {
    waiting,
    wait: () => {
      // The validation may end after the page was left.
      if (!shown.current) return;
      clicked.current = true;
      setWaiting(true);
    },
    giveUpProps: {
      onInput: giveUp,
      onClick: ({ target }: React.MouseEvent) => {
        if (target instanceof Element && target.closest("button")?.type === "button") giveUp();
      },
    },
  };
}
