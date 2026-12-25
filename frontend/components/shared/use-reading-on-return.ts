import { useEffect, useEffectEvent, useRef } from "react";
import { focusManager } from "@tanstack/react-query";
import { isShown } from "./shown-element";
import { useUnsavedText } from "./use-unsaved-text";

const away = 60_000;
const retryEvery = 1_000;
const openSheets = "[role=dialog][data-state=open], [role=alertdialog][data-state=open]";

// A tab left behind is read again by TanStack Query when it is seen. A page that stayed in sight while the person used the
// phone never is, so it is read when they come back to it: to the window, or to the page after a minute without a touch.
// Not over an open sheet nor over what was typed: it waits, and goes with the first touch after that.
export function useReadingOnReturn() {
  const lastTouch = useRef(0);
  const nextTry = useRef(0);
  const isDue = useRef(false);
  const hasUnsavedText = useUnsavedText();
  const touch = useEffectEvent(({ type }: Event) => {
    const now = Date.now();
    if (type === "focus" || now - lastTouch.current >= away) isDue.current = true;
    lastTouch.current = now;
    if (!isDue.current || now < nextTry.current) return;
    nextTry.current = now + retryEvery;
    const isBusy =
      [...document.querySelectorAll<HTMLElement>(openSheets)].some(isShown) || hasUnsavedText({ onlyShown: true });
    if (isBusy) return;
    isDue.current = false;
    focusManager.onFocus();
  });

  useEffect(() => {
    lastTouch.current = Date.now();
    const listener = (event: Event) => touch(event);
    const options = { capture: true, passive: true };
    // Before the click: the pointer that comes near already asks for it.
    const touches = ["pointermove", "pointerdown", "keydown"];
    // Not in the capture phase, where the focus of every field passes too.
    window.addEventListener("focus", listener);
    for (const type of touches) window.addEventListener(type, listener, options);
    return () => {
      window.removeEventListener("focus", listener);
      for (const type of touches) window.removeEventListener(type, listener, options);
    };
  }, []);
}
