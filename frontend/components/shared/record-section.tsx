"use client";

import { useState } from "react";
import { FormField } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { RecordRow, useRows } from "./record-rows";
import { shownElement } from "./shown-element";

export function RecordSection({
  id,
  title,
  action,
  headingRef,
  summary,
  opensFor,
  children,
}: {
  id: string;
  title: string;
  action?: React.ReactNode;
  headingRef?: React.Ref<HTMLHeadingElement>;
  // Only inside RecordRows: what the closed row says, and what of the address opens it.
  summary?: string;
  opensFor?: string | null;
  children: React.ReactNode;
}) {
  if (useRows()) {
    return (
      <RecordRow {...{ id, title, headingRef, summary, opensFor }}>
        {children}
        {action}
      </RecordRow>
    );
  }
  return (
    <section aria-labelledby={id}>
      <Card className="gap-4 p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 id={id} ref={headingRef} tabIndex={-1} className="text-base font-semibold">
            {title}
          </h2>
          {action}
        </div>
        {children}
      </Card>
    </section>
  );
}

export function SectionJump({ sections }: { sections: { id: string; title: string }[] }) {
  const [chosen, setChosen] = useState("");
  return (
    <div className="lg:hidden">
      <FormField label="Ir para">
        {(control) => (
          <div className="flex gap-3">
            <NativeSelect {...control} value={chosen} onChange={(event) => setChosen(event.target.value)}>
              <NativeSelectOption value="">Escolha uma seção</NativeSelectOption>
              {sections.map(({ id, title }) => (
                <NativeSelectOption key={id} value={id}>
                  {title}
                </NativeSelectOption>
              ))}
            </NativeSelect>
            <Button
              variant="outline"
              className="h-11 md:h-9"
              onClick={() => {
                if (chosen) shownElement(`#${chosen}`)?.focus();
              }}
            >
              Ir{" "}<span className="sr-only">para a seção</span>
            </Button>
          </div>
        )}
      </FormField>
    </div>
  );
}
