import { useRef, useState } from "react";
import { shownElement, shownTitle } from "@/components/shared/shown-element";

export type Editor = {
  // The field that takes the focus, when the person came from "Falta preencher".
  field: string | undefined;
  show: (opener: HTMLElement, field?: string) => void;
  sheet: { open: boolean; onOpenChange: (open: boolean) => void; onCloseAutoFocus: (event: Event) => void };
};

// One sheet at a time. The focus goes back to the button that opened it, or to the heading with the id `sectionId`, or
// to the title when the whole property is gone.
// Without the record nothing is being edited: read once more, its sheet would open again without what was typed.
export function useEditors(isShown = true) {
  const [editing, setEditing] = useState<{ sectionId: string; field: string | undefined }>();
  if (editing && !isShown) setEditing(undefined);
  const opener = useRef<HTMLElement>(null);
  return (sectionId: string): Editor => ({
    field: editing?.sectionId === sectionId ? editing.field : undefined,
    show(button, field) {
      opener.current = button;
      setEditing({ sectionId, field });
    },
    sheet: {
      open: editing?.sectionId === sectionId,
      onOpenChange(open) {
        if (!open) setEditing(undefined);
      },
      onCloseAutoFocus(event) {
        event.preventDefault();
        const button = opener.current?.isConnected ? opener.current : null;
        (button ?? shownElement(`#${sectionId}`) ?? shownTitle())?.focus();
      },
    },
  });
}
