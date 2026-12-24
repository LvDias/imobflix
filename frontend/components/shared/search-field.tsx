"use client";

import { useEffect, useEffectEvent, useState } from "react";
import { FormField } from "@/components/shared/form-field";
import { Input } from "@/components/ui/input";

export function SearchField({
  label,
  search,
  onSearch,
  ref,
  children,
}: {
  label: string;
  search: string;
  onSearch: (text: string) => void;
  ref: React.Ref<HTMLInputElement>;
  children?: React.ReactNode;
}) {
  const [typed, setTyped] = useState(search);
  const [applied, setApplied] = useState(search);
  if (search !== applied) {
    setApplied(search);
    setTyped(search);
  }
  const wanted = typed.trim();
  const apply = useEffectEvent((text: string) => {
    setApplied(text);
    onSearch(text);
  });

  useEffect(() => {
    if (wanted === applied) return;
    const timer = setTimeout(() => apply(wanted), 300);
    return () => clearTimeout(timer);
  }, [applied, wanted]);

  return (
    <FormField label={label}>
      {(control) => (
        <div className="flex gap-3">
          <Input
            {...control}
            ref={ref}
            type="search"
            autoComplete="off"
            maxLength={200}
            value={typed}
            onChange={(event) => setTyped(event.target.value)}
          />
          {children}
        </div>
      )}
    </FormField>
  );
}
