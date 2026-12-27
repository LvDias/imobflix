import { EditButton } from "@/components/shared/edit-button";
import { RecordSection } from "@/components/shared/record-section";
import { RecordSheet, type RecordFormProps } from "../../record/components/record-form";
import type { Editor } from "../../record/components/use-editors";
import { usePropertyPermissions } from "../../shared/api/use-properties";
import { useDevelopmentWrites, type Development } from "../api/use-developments";

export type SectionProps = { id: string; title: string; development: Development; editor: Editor };
export type DevelopmentFormProps = RecordFormProps<Development>;

export function EditableSection({
  development,
  editor,
  Form,
  children,
  ...section
}: SectionProps & {
  // What the closed row says.
  summary?: string;
  Form: React.ComponentType<DevelopmentFormProps>;
  children: React.ReactNode;
}) {
  const { canWrite } = usePropertyPermissions();
  const { reload } = useDevelopmentWrites();
  return (
    <RecordSection
      {...section}
      action={canWrite && <EditButton of={section.title} onClick={(event) => editor.show(event.currentTarget)} />}
    >
      {children}
      {canWrite && (
        <RecordSheet title={`Editar ${section.title}`} record={development} reload={reload} editor={editor}>
          {(props) => <Form {...props} />}
        </RecordSheet>
      )}
    </RecordSection>
  );
}
