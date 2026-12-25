import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { states } from "@/lib/states";

const options = states.map(({ code, name }) => ({ value: code, label: `${code} – ${name}` }));

export function OptionSelect({
  options,
  ...props
}: Omit<React.ComponentProps<"select">, "size"> & { options: { value: string; label: string }[] }) {
  return (
    <NativeSelect {...props}>
      <NativeSelectOption value="">Escolha</NativeSelectOption>
      {options.map(({ value, label }) => (
        <NativeSelectOption key={value} value={value}>
          {label}
        </NativeSelectOption>
      ))}
    </NativeSelect>
  );
}

export function StateSelect(props: Omit<React.ComponentProps<"select">, "size">) {
  return <OptionSelect {...props} options={options} />;
}
