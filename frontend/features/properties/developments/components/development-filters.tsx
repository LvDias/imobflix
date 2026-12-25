import { FormField } from "@/components/shared/form-field";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { Choice, optionsOf, PlaceChoices, PriceRange, type PriceRangeHandle } from "../../list/components/filter-fields";
import { worksLabels } from "../format";
import { sortLabels, type DevelopmentAddress } from "./use-development-address";

type Props = { address: DevelopmentAddress };

export function WorksFilter({ address: { change, values } }: Props) {
  return (
    <Choice
      label="Obra"
      all="Todas"
      value={values.obra}
      options={optionsOf(worksLabels)}
      onChange={(obra) => void change({ obra })}
    />
  );
}

export function SortChoice({ address: { change, values } }: Props) {
  const sorts = optionsOf(sortLabels);
  return (
    <FormField label="Ordenar">
      {(control) => (
        <NativeSelect
          {...control}
          value={values.ordem}
          onChange={(event) => void change({ ordem: sorts.find(([sort]) => sort === event.target.value)?.[0] ?? null })}
        >
          {sorts.map(([sort, name]) => (
            <NativeSelectOption key={sort} value={sort}>
              {name}
            </NativeSelectOption>
          ))}
        </NativeSelect>
      )}
    </FormField>
  );
}

export function AllFilters({ address, priceRef }: Props & { priceRef: React.Ref<PriceRangeHandle> }) {
  const { change, places, values } = address;
  return (
    <>
      <PlaceChoices {...values} places={places} onChange={(place) => void change(place)} />
      <WorksFilter address={address} />
      <Choice
        label="Quartos"
        all="Qualquer"
        value={values.quartos === null ? null : String(values.quartos)}
        options={["1", "2", "3", "4", "5"].map((count) => [count, `${count} ou mais`])}
        onChange={(count) => void change({ quartos: count === null ? null : Number(count) })}
      />
      <PriceRange {...values} ref={priceRef} onChange={(range) => void change(range)} />
    </>
  );
}
