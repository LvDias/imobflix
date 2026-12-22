"use client";

import { cn } from "cn";
import { Input } from "@/components/ui/input";
import { formatDocument, type DocumentType } from "./document-number";
import { formatInput } from "./format-input";

export function DocumentField({
  documentType,
  className,
  onChange,
  ...props
}: Omit<React.ComponentProps<"input">, "type"> & { documentType: DocumentType }) {
  const format = (value: string) => formatDocument(documentType, value);
  return (
    <Input
      autoComplete="off"
      autoCapitalize="characters"
      spellCheck={false}
      {...props}
      type="text"
      inputMode={documentType === "cpf" ? "numeric" : "text"}
      className={cn("tabular-nums", className)}
      onChange={(event) => {
        formatInput(event.currentTarget, format, documentType === "cpf" ? /\d/ : /[\da-z]/i);
        onChange?.(event);
      }}
    />
  );
}
