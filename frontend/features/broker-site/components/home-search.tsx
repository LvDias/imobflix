import type { SiteLinks } from "../links";
import { purposeWords } from "../links";
import type { ListingPage, Purpose } from "../types";
import { buttonClass } from "./site-button";
import { wrap } from "./site-frame";
import { FilterSelect, PriceInput, categoryOptions, placeOptions } from "./filter-fields";

type HomeSearchProps = { links: SiteLinks; purposes: Purpose[]; facets: ListingPage["facets"][] };

const wishes: Record<Purpose, string> = { sale: "Comprar", rent: "Alugar" };
const until = { sale: "Preço até", rent: "Aluguel até, por mês" };

// What the site has in any purpose, once each.
const merged = <Item,>(lists: Item[][], key: (item: Item) => string) => [
  ...new Map(lists.flat().map((item) => [key(item), item])).values(),
];

export function HomeSearch({ links, purposes, facets }: HomeSearchProps) {
  const categories = merged(facets.map((facet) => facet.categories), (item) => item.category);
  const districts = merged(facets.map((facet) => facet.districts), (item) => item.name);
  const hasBoth = purposes.length > 1;
  return (
    <section className="bg-muted">
      <div className={`${wrap} pt-8 pb-9`}>
        <h2>Encontre um imóvel</h2>
        <form
          role="search"
          aria-label="Buscar imóveis"
          action={links.list()}
          className="group/search mt-5 grid gap-4 md:grid-cols-2 lg:grid-cols-[auto_1fr_1fr_1fr_auto] lg:items-end"
        >
          {hasBoth ? (
            <fieldset>
              <legend className="mb-1.5 font-semibold">O que você procura?</legend>
              <div className="flex flex-wrap">
                {(["sale", "rent"] as const).map((purpose) => (
                  <label key={purpose} className="not-first:-ml-px">
                    <input
                      type="radio"
                      name="finalidade"
                      value={purposeWords[purpose]}
                      defaultChecked={purpose === "sale"}
                      className="peer sr-only"
                    />
                    <span className="inline-flex min-h-11 cursor-pointer items-center border border-input bg-background px-5 peer-checked:border-foreground peer-checked:bg-foreground peer-checked:text-background peer-focus-visible:relative peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-ring">
                      {wishes[purpose]}
                    </span>
                  </label>
                ))}
              </div>
            </fieldset>
          ) : (
            <input type="hidden" name="finalidade" value={purposeWords[purposes[0]]} />
          )}
          <FilterSelect id="busca-tipo" label="Tipo" name="tipo" any="Todos" options={categoryOptions(categories, false)} />
          <FilterSelect id="busca-bairro" label="Bairro" name="bairro" any="Todos" options={placeOptions(districts, false)} />
          <PriceInput
            id="busca-preco"
            name="preco-ate"
            label={
              hasBoth ? (
                // By CSS, so that it is right also without JavaScript.
                <>
                  <span className="group-has-[[value=alugar]:checked]/search:hidden">{until.sale}</span>
                  <span className="hidden group-has-[[value=alugar]:checked]/search:inline">{until.rent}</span>
                </>
              ) : (
                until[purposes[0]]
              )
            }
          />
          <button type="submit" className={buttonClass("solid")}>
            Buscar
          </button>
        </form>
      </div>
    </section>
  );
}
