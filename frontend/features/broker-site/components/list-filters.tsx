import { SlidersHorizontal } from "lucide-react";
import { purposeWords } from "../links";
import { pricesOf, type Filters } from "../list-query";
import type { ListingPage, Purpose } from "../types";
import { FilterSelect, PriceInput, categoryOptions, placeOptions } from "./filter-fields";
import { buttonClass } from "./site-button";

const orMore = [1, 2, 3, 4].map((least) => ({ value: least, label: `${least} ou mais` }));

type ListFiltersProps = {
  action: string;
  purpose: Purpose;
  filters: Filters;
  facets: ListingPage["facets"];
  used: number;
};

// A form that the browser sends by itself: the page of the answer has the filters in its address.
export function ListFilters({ action, purpose, filters, facets, used }: ListFiltersProps) {
  const { isFromWrong, isUntilWrong, isReversed } = pricesOf(filters);
  const hasProblem = isFromWrong || isUntilWrong || isReversed;
  const isRent = purpose === "rent";
  const about = [isRent ? "sobre-aluguel" : undefined, isReversed ? "faixa-trocada" : undefined].filter(Boolean).join(" ");
  return (
    <details open={hasProblem} className="site-filters mt-3">
      <summary className={buttonClass("outline", "cursor-pointer list-none [&::-webkit-details-marker]:hidden")}>
        <SlidersHorizontal aria-hidden />
        Filtrar{used > 0 && ` (${used})`}
      </summary>
      <form
        action={action}
        aria-label="Filtros"
        className="mt-3 grid items-start gap-4 bg-muted p-4 sm:grid-cols-2 lg:mt-0 lg:grid-cols-4"
      >
        <input type="hidden" name="finalidade" value={purposeWords[purpose]} />
        <FilterSelect id="tipo" label="Tipo" name="tipo" any="Todos" value={filters.category} options={categoryOptions(facets.categories)} />
        {facets.cities.length > 1 && (
          <FilterSelect id="cidade" label="Cidade" name="cidade" any="Todas" value={filters.city} options={placeOptions(facets.cities)} />
        )}
        <FilterSelect id="bairro" label="Bairro" name="bairro" any="Todos" value={filters.district} options={placeOptions(facets.districts)} />
        <PriceInput
          id="preco-de"
          name="preco-de"
          label={isRent ? "Aluguel de" : "Preço de"}
          value={filters.from}
          isWrong={isFromWrong}
          isInvalid={isFromWrong || isReversed}
          describedBy={about}
        />
        <PriceInput
          id="preco-ate"
          name="preco-ate"
          label={isRent ? "Aluguel até" : "Preço até"}
          value={filters.until}
          isWrong={isUntilWrong}
          isInvalid={isUntilWrong || isReversed}
          describedBy={about}
        />
        {isRent && (
          <p id="sobre-aluguel" className="text-sm text-muted-foreground sm:col-span-2 lg:col-span-1 lg:pt-8">
            Aluguel por mês, sem condomínio e IPTU
          </p>
        )}
        <FilterSelect id="quartos" label="Quartos" name="quartos" any="Qualquer" value={filters.bedrooms} options={orMore} />
        <FilterSelect id="vagas" label="Vagas" name="vagas" any="Qualquer" value={filters.parking} options={orMore} />
        <FilterSelect
          id="ordem"
          label="Ordenar"
          name="ordem"
          any="Mais recentes"
          value={filters.sort}
          options={[
            { value: "menor-preco", label: "Menor preço" },
            { value: "maior-preco", label: "Maior preço" },
            ...(filters.category ? [{ value: "maior-area", label: "Maior área" }] : []),
          ]}
        />
        <button type="submit" className={buttonClass("solid", "self-end")}>
          Ver imóveis
        </button>
      </form>
    </details>
  );
}
