"use client";

import { EditButton } from "@/components/shared/edit-button";
import { RecordSection } from "@/components/shared/record-section";
import { useCanEditProperty, type Property } from "../../shared/api/use-properties";
import { PropertySheet, type PropertyFormProps } from "./property-form";
import type { Editor } from "./use-editors";

export type SectionProps = { id: string; title: string; property: Property; editor: Editor };

export function EditableSection({
  property,
  editor,
  Form,
  children,
  ...section
}: SectionProps & {
  // What the closed row says.
  summary?: string; Form: React.ComponentType<PropertyFormProps>; children: React.ReactNode }) {
  const canEdit = useCanEditProperty(property) && !property.anonymized_at;
  return (
    <RecordSection
      {...section}
      action={canEdit && <EditButton of={section.title} onClick={(event) => editor.show(event.currentTarget)} />}
    >
      {children}
      {canEdit && (
        <PropertySheet title={`Editar ${section.title}`} property={property} editor={editor}>
          {(props) => <Form {...props} />}
        </PropertySheet>
      )}
    </RecordSection>
  );
}
