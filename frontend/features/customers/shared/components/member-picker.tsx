"use client";

import { useRef } from "react";
import { CheckboxList } from "@/components/shared/checkbox-list";
import { FieldProblem } from "@/components/shared/field-problem";
import { RadioField } from "@/components/shared/radio-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { useAllMembers, type Member } from "../api/use-members";
import { LoadFailure } from "./load-failure";
import { LoadingRows } from "./loading-rows";

type MemberPickerProps = { legend: string; help?: string; error?: string; canBe?: (member: Member) => boolean; ref?: React.RefCallback<HTMLElement> } & (
  | { several: true; value: string[]; onChange: (memberIds: string[]) => void }
  | { several?: false; nobody?: string; value: string; onChange: (memberId: string) => void }
);

export function MemberPicker({ legend, help, error, canBe = () => true, ref, ...choice }: MemberPickerProps) {
  const groupRef = useRef<HTMLFieldSetElement>(null);
  const { data: members, isFetching, isLoadingError, refetch } = useAllMembers();
  const options = members?.filter(canBe).map(({ id, name, is_current_user }) => ({
    id,
    label: is_current_user ? `${name} (você)` : name,
  }));

  if (options && !choice.several) {
    return (
      <RadioField
        ref={ref}
        legend={legend}
        help={help}
        error={error}
        options={[
          ...options.map(({ id, label }) => ({ value: id, label })),
          ...(choice.nobody ? [{ value: "", label: choice.nobody }] : []),
        ]}
        value={choice.value}
        onValueChange={choice.onChange}
        className="gap-0"
      />
    );
  }
  return (
    <FieldSet
      ref={(node) => {
        groupRef.current = node;
        ref?.(node);
      }}
      tabIndex={-1}
      className="gap-2"
    >
      <FieldLegend variant="label" className="mb-1">
        {legend}
      </FieldLegend>
      {isLoadingError && (
        <LoadFailure
          retrying={isFetching}
          onRetry={() => {
            groupRef.current?.focus();
            void refetch();
          }}
        />
      )}
      {!options && !isLoadingError && <LoadingRows />}
      {options && choice.several && <CheckboxList options={options} value={choice.value} onChange={choice.onChange} />}
      {error && <FieldProblem>{error}</FieldProblem>}
    </FieldSet>
  );
}
