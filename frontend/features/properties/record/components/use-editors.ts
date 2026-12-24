import { useRef, useState } from "react";

export type Editor = {
  // The field that takes the focus, when the person came from "Falta preencher".
  field: string | undefined;
  show: (opener: HTMLElement, field?: string) => void;
  sheet: { open: boolean; onOpenChange: (open: boolean) => void; onCloseAutoFocus: (event: Event) => void };
};

// One sheet at a time. `sectionId` is the id of the heading that takes the focus when the button that opened it is gone.
export function useEditors() {
  const [editing, setEditing] = useState<{ sectionId: string; field: string | undefined }>();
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
        (opener.current?.isConnected ? opener.current : document.getElementById(sectionId))?.focus();
      },
    },
  });
}
