import { useEffect, useRef } from "react";
import { Controller, type Control, type FieldPathByValue, type FieldValues } from "react-hook-form";
import { CheckboxRow } from "@/components/shared/checkbox-row";

// A box that a value asks for before saving. When only the API asked, it comes to the screen refused, and takes the focus.
export function ConfirmTick<Values extends FieldValues>({
  control,
  name,
  label,
  hint,
  isNeeded,
}: {
  control: Control<Values>;
  name: FieldPathByValue<Values, boolean>;
  label: string;
  hint: string;
  isNeeded: boolean;
}) {
  return (
    <Controller
      control={control}
      name={name}
      render={({ field: { onChange, ref, value, ...field }, fieldState: { error } }) =>
        isNeeded || value || error ? (
          <Tick
            {...field}
            fieldRef={ref}
            label={label}
            hint={hint}
            error={error?.message}
            checked={value}
            onCheckedChange={(checked) => onChange(checked === true)}
          />
        ) : (
          <></>
        )
      }
    />
  );
}

function Tick({ fieldRef, ...props }: React.ComponentProps<typeof CheckboxRow> & { fieldRef: React.Ref<HTMLButtonElement> }) {
  const boxRef = useRef<HTMLDivElement>(null);
  const wasRefused = useRef(Boolean(props.error));
  useEffect(() => {
    if (wasRefused.current) boxRef.current?.querySelector<HTMLElement>('[role="checkbox"]')?.focus();
  }, []);
  return (
    <div ref={boxRef}>
      <CheckboxRow {...props} ref={fieldRef} />
    </div>
  );
}
