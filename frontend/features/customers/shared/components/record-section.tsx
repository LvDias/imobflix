"use client";

import { FormField } from "@/components/shared/form-field";
import { Card } from "@/components/ui/card";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";

export function RecordSection({
  id,
  title,
  action,
  headingRef,
  children,
}: {
  id: string;
  title: string;
  action?: React.ReactNode;
  headingRef?: React.Ref<HTMLHeadingElement>;
  children: React.ReactNode;
}) {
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
  return (
    <div className="lg:hidden">
      <FormField label="Ir para">
        {(control) => (
          <NativeSelect
            {...control}
            value=""
            onChange={(event) => document.getElementById(event.target.value)?.focus()}
          >
            <NativeSelectOption value="">Escolha uma seção</NativeSelectOption>
            {sections.map(({ id, title }) => (
              <NativeSelectOption key={id} value={id}>
                {title}
              </NativeSelectOption>
            ))}
          </NativeSelect>
        )}
      </FormField>
    </div>
  );
}
