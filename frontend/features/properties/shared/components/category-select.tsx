import { NativeSelect, NativeSelectOptGroup, NativeSelectOption } from "@/components/ui/native-select";
import { categoryGroups, categoryLabels } from "../options";

export function CategorySelect({
  empty,
  ...props
}: Omit<React.ComponentProps<"select">, "size" | "children"> & { empty?: string }) {
  return (
    <NativeSelect {...props}>
      {empty && <NativeSelectOption value="">{empty}</NativeSelectOption>}
      {categoryGroups.map(({ label, categories }) => (
        <NativeSelectOptGroup key={label} label={label}>
          {categories.map((category) => (
            <NativeSelectOption key={category} value={category}>
              {categoryLabels[category]}
            </NativeSelectOption>
          ))}
        </NativeSelectOptGroup>
      ))}
    </NativeSelect>
  );
}
