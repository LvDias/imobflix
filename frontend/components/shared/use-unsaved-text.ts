import { useEffect, useRef } from "react";
import { isShown } from "./shown-element";

export function useUnsavedText() {
  const typed = useRef(new Map<HTMLInputElement | HTMLTextAreaElement, string>());
  useEffect(() => {
    const before = new WeakMap<EventTarget, string>();
    const fieldOf = ({ target }: Event) => {
      const isField = target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
      return isField && target.type !== "search" && target.closest("main form") ? target : undefined;
    };
    const enter = (event: Event) => {
      const field = fieldOf(event);
      if (field && !before.has(field)) before.set(field, field.value);
    };
    // The first typing knows better: a field focused as it opens may still be empty in the focus event.
    const start = (event: Event) => {
      const field = fieldOf(event);
      if (field && !typed.current.has(field)) before.set(field, field.value);
    };
    const type = (event: Event) => {
      const field = fieldOf(event);
      if (field) typed.current.set(field, before.get(field) ?? "");
    };
    document.addEventListener("focusin", enter);
    document.addEventListener("beforeinput", start);
    document.addEventListener("input", type);
    return () => {
      document.removeEventListener("focusin", enter);
      document.removeEventListener("beforeinput", start);
      document.removeEventListener("input", type);
    };
  }, []);
  // Asks the pages that already hold the browser from closing, and then any form that was typed in and is still open.
  // A form that is sending may say by itself what came of it, and then what it holds is not lost.
  // `onlyTyped`: photos on their way and the choices of an import hold the browser too, without a text.
  // `onlyShown`: not in the pages left behind, which Next keeps hidden.
  // `into` receives the forms that were typed in.
  return ({
    ignoresSending = false,
    onlyTyped = false,
    onlyShown = false,
    into,
  }: { ignoresSending?: boolean; onlyTyped?: boolean; onlyShown?: boolean; into?: Set<Element> } = {}) => {
    const sending = "form[data-sending]";
    const isHeld = () => !window.dispatchEvent(new Event("beforeunload", { cancelable: true }));
    const fields = [...typed.current].filter(
      ([field, before]) =>
        field.isConnected &&
        field.value !== before &&
        !(ignoresSending && field.closest(sending)) &&
        (!onlyShown || isShown(field)),
    );
    for (const [field] of fields) if (field.form) into?.add(field.form);
    return fields.length > 0 || (!onlyTyped && !(ignoresSending && document.querySelector(sending)) && isHeld());
  };
}
