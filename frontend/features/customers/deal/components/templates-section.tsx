"use client";

import { useRef } from "react";
import { FormSheet } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import type { Deal } from "../api/use-deal";
import { TemplateSheet } from "./template-sheet";

export function TemplatesSection({ deal, ...section }: { id: string; title: string; deal: Deal }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { sheet, show } = useSheet(headingRef);
  return (
    <RecordSection {...section} headingRef={headingRef}>
      <Button variant="outline" className="h-11 w-fit md:h-9" onClick={(event) => show(event.currentTarget)}>
        Preencher um modelo
      </Button>
      <FormSheet title="Preencher um modelo" roomy startsAtTitle {...sheet}>
        <TemplateSheet deal={deal} />
      </FormSheet>
    </RecordSection>
  );
}
