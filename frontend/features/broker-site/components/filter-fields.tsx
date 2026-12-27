import { cn } from "cn";
import { Input } from "@/components/ui/input";
import { NativeSelect } from "@/components/ui/native-select";
import { categoryLabels } from "../text";
import type { ListingPage } from "../types";

export const control = "h-11 rounded-none bg-background md:h-11 md:text-base";

const byName = (a: string, b: string) => a.localeCompare(b, "pt-BR");

type FilterSelectProps = {
  id: string;
  label: string;
  name: string;
  any: string;
  value?: string | number;
  options: { value: string | number; label: string }[];
};

export function FilterSelect({ id, label, name, any, value = "", options }: FilterSelectProps) {
  return (
    <div className="grid min-w-0 gap-1.5">
      <label htmlFor={id} className="font-semibold">
        {label}
      </label>
      {/* The key: another page has another value, and a field keeps the one it had. */}
      <NativeSelect key={value} id={id} name={name} defaultValue={value} className={cn(control, "text-ellipsis")}>
        <option value="">{any}</option>
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </NativeSelect>
    </div>
  );
}

type PriceInputProps = {
  id: string;
  label: React.ReactNode;
  name: string;
  value?: string;
  isWrong?: boolean;
  describedBy?: string;
  isInvalid?: boolean;
};

export function PriceInput({ id, label, name, value, isWrong = false, isInvalid = isWrong, describedBy }: PriceInputProps) {
  const described = [isWrong ? `${id}-problem` : undefined, describedBy].filter(Boolean).join(" ");
  return (
    <div className="grid min-w-0 content-start gap-1.5">
      <label htmlFor={id} className="font-semibold">
        {label}
      </label>
      <Input
        key={value}
        id={id}
        name={name}
        inputMode="numeric"
        autoComplete="off"
        placeholder="R$"
        maxLength={20}
        defaultValue={value}
        aria-invalid={isInvalid || undefined}
        aria-describedby={described || undefined}
        className={control}
      />
      {isWrong && (
        <p id={`${id}-problem`} className="text-sm font-semibold text-destructive">
          Informe um valor em reais, como 350.000.
        </p>
      )}
    </div>
  );
}

type Facets = ListingPage["facets"];

const withCount = (label: string, count: number, isCounted: boolean) => (isCounted ? `${label} (${count})` : label);

export const categoryOptions = (categories: Facets["categories"], isCounted = true) =>
  categories
    .map(({ category, count }) => ({ value: category, label: withCount(categoryLabels[category], count, isCounted) }))
    .toSorted((a, b) => byName(a.label, b.label));

export const placeOptions = (places: Facets["districts"], isCounted = true) =>
  places
    .map(({ name, count }) => ({ value: name, label: withCount(name, count, isCounted) }))
    .toSorted((a, b) => byName(a.value, b.value));
