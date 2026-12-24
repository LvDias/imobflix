import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { useLeavingSheet } from "./form-sheet";
import { lastingNotice } from "./lasting-notice";
import { leftBeforeSaved } from "./messages";

// One notice for every form: the sheet may come back closed, and saving in the next one takes the notice away.
// Each has an id of its own: sonner removes a dismissed one later, by the id, and would take a new one with it.
let notice: string | number | undefined;

function dismissNotice() {
  if (notice !== undefined) toast.dismiss(notice);
  notice = undefined;
}

// For "Salvar" clicked while a list the form needs still loads. `wait` keeps the click, which submits the form again when
// the list arrives or fails. Spread `giveUpProps` on the form: changing something, or starting to leave, drops the click.
// So does leaving the page, which Next hides and may show again with the same state: that runs the effects once more.
// The person saw "Salvando…", so a notice says that nothing was saved. Closing the sheet on its own page says nothing.
export function useLateSubmit(form: React.RefObject<HTMLFormElement | null>, arriving: boolean) {
  const [waiting, setWaiting] = useState(false);
  const [arrived, setArrived] = useState(0);
  const shown = useRef(false);
  const clicked = useRef(false);
  const path = useRef("");
  const leaving = useLeavingSheet();
  if (waiting && (leaving || !arriving)) {
    setWaiting(false);
    if (!leaving) setArrived(arrived + 1);
  }
  function sayUnsaved() {
    if (window.location.pathname === path.current) return;
    dismissNotice();
    notice = toast.warning(leftBeforeSaved, lastingNotice);
  }
  useEffect(() => {
    shown.current = true;
    path.current = window.location.pathname;
    return () => {
      shown.current = false;
      if (clicked.current) sayUnsaved();
      clicked.current = false;
      setWaiting(false);
    };
  }, []);
  useEffect(() => {
    if (leaving) clicked.current = false;
  }, [leaving]);
  useEffect(() => {
    if (arrived === 0 || !clicked.current) return;
    clicked.current = false;
    // The event of a click, so that whoever listens to the submit is heard again.
    form.current?.requestSubmit();
  }, [arrived, form]);
  const giveUp = () => {
    clicked.current = false;
    setWaiting(false);
  };
  return {
    waiting,
    wait: () => {
      // The validation may end after the page was left.
      if (!shown.current) return sayUnsaved();
      clicked.current = true;
      setWaiting(true);
    },
    giveUpProps: {
      onInput: giveUp,
      onClick: ({ target }: React.MouseEvent) => {
        const button = target instanceof Element ? target.closest("button") : null;
        if (button?.type === "button") giveUp();
        else if (button) dismissNotice();
      },
    },
  };
}
