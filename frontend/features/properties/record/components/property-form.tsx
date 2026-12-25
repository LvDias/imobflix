"use client";

import type { FieldValues } from "react-hook-form";
import { usePropertyWrites, type Property } from "../../shared/api/use-properties";
import { RecordForm, RecordSheet, type RecordFormProps } from "./record-form";
import type { Editor } from "./use-editors";

export type PropertyFormProps = Omit<RecordFormProps<Property>, "record"> & { property: Property };

export function PropertySheet({
  property,
  children,
  ...props
}: {
  title: string;
  property: Property;
  editor: Editor;
  children: (props: PropertyFormProps) => React.ReactNode;
}) {
  const { reload } = usePropertyWrites();
  return (
    <RecordSheet {...props} record={property} reload={reload}>
      {({ record, ...form }) => children({ ...form, property: record })}
    </RecordSheet>
  );
}

export function PropertyForm<Values extends FieldValues>({
  property,
  ...props
}: Omit<React.ComponentProps<typeof RecordForm<Values, unknown>>, "onGone"> & { property: Property }) {
  const { reload } = usePropertyWrites();
  return <RecordForm {...props} onGone={() => void reload(property.id).catch(() => {})} />;
}
