"use client";

import { FormField } from "@/components/shared/form-field";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { useCurrentUser } from "@/lib/session";
import { useInAgency, usePropertyPermissions } from "../../shared/api/use-properties";
import { CategorySelect } from "../../shared/components/category-select";
import { categoryLabels, keysOf, priceKindLabels, statuses, type PriceKind } from "../../shared/options";
import { CaptorChoice, Choice, PlaceChoices, PriceRange, optionsOf, type PriceRangeHandle } from "./filter-fields";
import { authorizationLabels, isPriceSort, sideLabels, sortLabels, statusLabels, type PropertyAddress } from "./use-property-address";

type Props = { address: PropertyAddress };

export function PurposeFilter({ address: { values, change } }: Props) {
  function choose(finalidade: PriceKind | null) {
    // A sale price makes no sense as a rent.
    void change({ finalidade, de: null, ate: null, ...(!finalidade && isPriceSort(values.ordem) && { ordem: null }) });
  }
  return <Choice label="Finalidade" all="Todas" value={values.finalidade} options={optionsOf(priceKindLabels)} onChange={choose} />;
}

export function StatusFilter({ address: { values, change } }: Props) {
  const options = [...keysOf(statuses), "all" as const].map((status) => [status, statusLabels[status]] as const);
  return (
    <Choice
      label="Situação"
      all="No mercado"
      value={values.situacao}
      options={options}
      onChange={(situacao) => void change({ situacao })}
    />
  );
}

export function SortChoice({ address: { values, change } }: Props) {
  const sorts = optionsOf(sortLabels).filter(([sort]) => values.finalidade || !isPriceSort(sort));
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

function AgencyFilters({ address: { captors, change, values } }: Props) {
  const inAgency = useInAgency();
  const { canManage } = usePropertyPermissions();
  const isAssistant = useCurrentUser().data?.workspace?.role === "assistant";
  if (!inAgency) return null;
  return (
    <>
      {/* An assistant sees only the ones of the agency, and is the captor of none. */}
      {!isAssistant && (
        <Choice
          label="De quem"
          all="Todos"
          value={values.de_quem}
          options={optionsOf(sideLabels).filter(([side]) => canManage || side !== "captors")}
          onChange={(de_quem) => void change({ de_quem })}
        />
      )}
      <CaptorChoice captors={captors} value={values.captador} onChange={(captador) => void change({ captador })} />
      {canManage && (
        <Choice
          label="Pode ser repetido"
          all="Todos"
          value={values.repetido}
          options={[["sim", "Só os que podem ser repetidos"]]}
          onChange={(repetido) => void change({ repetido })}
        />
      )}
    </>
  );
}

export function AllFilters({ address, priceRef }: Props & { priceRef: React.Ref<PriceRangeHandle> }) {
  const { change, places, values } = address;
  return (
    <>
      <PurposeFilter address={address} />
      <StatusFilter address={address} />
      <Choice
        label="Autorização"
        all="Todas"
        value={values.autorizacao}
        options={optionsOf(authorizationLabels)}
        onChange={(autorizacao) => void change({ autorizacao })}
      />
      <AgencyFilters address={address} />
      <FormField label="Categoria">
        {(control) => (
          <CategorySelect
            {...control}
            empty="Todas"
            value={values.categoria ?? ""}
            onChange={(event) =>
              void change({ categoria: keysOf(categoryLabels).find((category) => category === event.target.value) ?? null })
            }
          />
        )}
      </FormField>
      <PlaceChoices {...values} places={places} onChange={(place) => void change(place)} />
      <PriceRange
        key={values.finalidade}
        ref={priceRef}
        {...values}
        disabled={!values.finalidade}
        help={values.finalidade ? undefined : "Escolha Venda ou Locação para filtrar por preço."}
        onChange={(range) => void change(range)}
      />
      <Choice
        label="Quartos"
        all="Qualquer"
        value={values.quartos === null ? null : String(values.quartos)}
        options={["1", "2", "3", "4", "5"].map((count) => [count, `${count} ou mais`])}
        onChange={(count) => void change({ quartos: count === null ? null : Number(count) })}
      />
    </>
  );
}
