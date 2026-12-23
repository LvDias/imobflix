import { NativeSelectOptGroup, NativeSelectOption } from "@/components/ui/native-select";
import { entryGroups, type EntryGroup } from "../../shared/amounts";
import type { Category } from "../../shared/api/use-catalog";

export function Choices({ options }: { options: { value: string; label: string }[] }) {
  return options.map(({ value, label }) => (
    <NativeSelectOption key={value} value={value}>
      {label}
    </NativeSelectOption>
  ));
}

export function RecordChoices({
  records,
  toValue = (id) => id,
}: {
  records: { id: string; name: string }[];
  toValue?: (id: string) => string;
}) {
  return <Choices options={records.map(({ id, name }) => ({ value: toValue(id), label: name }))} />;
}

export function CategoryChoices({ categories, groups }: { categories: Category[]; groups: readonly EntryGroup[] }) {
  return groups.map((group) => {
    const records = categories.filter((category) => category.group === group);
    if (records.length === 0) return null;
    return (
      <NativeSelectOptGroup key={group} label={entryGroups[group].label}>
        <RecordChoices records={records} />
      </NativeSelectOptGroup>
    );
  });
}
