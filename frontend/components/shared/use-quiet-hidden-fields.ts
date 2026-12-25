import { useEffect } from "react";
import { isShown } from "./shown-element";

// A page that Next hides takes the focus from its field. By then `register` may have let go of the input, and would read
// the field as empty: what was typed is already in the form, so nobody needs to hear that the field was left.
export function useQuietHiddenFields() {
  useEffect(() => {
    const quiet = (event: FocusEvent) => {
      const field = event.target;
      if (field instanceof HTMLElement && field.matches("input, textarea, select") && !isShown(field)) event.stopPropagation();
    };
    // From the window, before React, which listens on the document and on the body of the sheets.
    window.addEventListener("focusout", quiet, true);
    return () => window.removeEventListener("focusout", quiet, true);
  }, []);
}
