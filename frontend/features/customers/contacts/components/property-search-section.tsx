"use client";

import Link from "next/link";
import { useRef } from "react";
import { FormSheet } from "@/components/shared/form-sheet";
import { categoryLabels, propertyPrices } from "@/components/shared/property-text";
import { nothingYet } from "@/components/shared/record-rows";
import { Button } from "@/components/ui/button";
import { LoadMore } from "@/features/customers/shared/components/load-more";
import { MatchReasons } from "@/features/customers/shared/components/match-reasons";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { canMatch, priceText, reasonsOfProperty, type PropertySearch } from "@/features/customers/shared/components/search-text";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { Value, Values } from "@/features/customers/shared/components/values";
import type { Contact } from "../api/use-contacts";
import { useMatchingProperties, usePropertySearch, type MatchingProperty } from "../api/use-property-search";
import { PropertySearchForm } from "./property-search-form";

type Section = { id: string; title: string };

export function PropertySearchSection({ contact, id, title }: Section & { contact: Contact }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = usePropertySearch(contact.id);
  const { show, sheet } = useSheet(headingRef);
  const search = query.data?.search;
  const isFilled = Boolean(search && (search.purpose || canMatch(search)));
  return (
    <RecordSection
      id={id}
      title={title}
      headingRef={headingRef}
      summary={query.data === undefined ? undefined : isFilled ? "Preenchido" : "Nada informado"}
    >
      <RecordBlock query={query} headingRef={headingRef} what="o que o cliente procura">
        {() => (
          <>
            {search && isFilled ? (
              <Filled search={search} />
            ) : (
              <p className="text-sm text-muted-foreground">Nada informado.</p>
            )}
            <Button
              variant="outline"
              className="h-11 w-full md:h-9 md:w-fit"
              onClick={(event) => show(event.currentTarget)}
            >
              {isFilled ? "Editar o que procura" : "Preencher o que procura"}
            </Button>
          </>
        )}
      </RecordBlock>
      <FormSheet title="O que procura" {...sheet}>
        <PropertySearchForm
          contactId={contact.id}
          stored={query.data ?? null}
          onSaved={() => sheet.onOpenChange(false)}
        />
      </FormSheet>
    </RecordSection>
  );
}

function Filled({ search }: { search: PropertySearch }) {
  const { bedrooms_from, categories, city, districts, purpose, state } = search;
  const price = priceText(search);
  return (
    <Values>
      {purpose && <Value label="Quer">{purpose === "sale" ? "Comprar" : "Alugar"}</Value>}
      {city && <Value label="Cidade">{`${city}, ${state}`}</Value>}
      {districts.length > 0 && <Value label="Bairros">{districts.join(", ")}</Value>}
      {categories.length > 0 && (
        <Value label="Tipos de imóvel">{categories.map((category) => categoryLabels[category]).join(", ")}</Value>
      )}
      {bedrooms_from && <Value label="Quartos">{`${bedrooms_from} ou mais`}</Value>}
      {price && <Value label="Preço">{price}</Value>}
    </Values>
  );
}

export function MatchingProperties({ contactId, ...section }: Section & { contactId: string }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const searchQuery = usePropertySearch(contactId);
  const query = useMatchingProperties(contactId, searchQuery.data);
  const total = query.data?.total;
  const what = "os imóveis que combinam";
  return (
    <RecordSection {...section} headingRef={headingRef} summary={total === undefined ? undefined : total ? String(total) : nothingYet}>
      <RecordBlock query={searchQuery} headingRef={headingRef} what={what}>
        {(stored) =>
          stored && canMatch(stored.search) ? (
            <>
              <RecordBlock query={query} headingRef={headingRef} what={what}>
                {({ rows, total }) =>
                  total === 0 ? (
                    <p className="text-sm">Nenhum imóvel disponível combina com o que ele procura.</p>
                  ) : (
                    <>
                      <ul ref={listRef} className="divide-y">
                        {rows.map((property) => (
                          <PropertyRow key={property.id} property={property} search={stored.search} />
                        ))}
                      </ul>
                      <LoadMore query={query} listRef={listRef}>
                        Carregar mais
                      </LoadMore>
                    </>
                  )
                }
              </RecordBlock>
              <p className="text-sm text-muted-foreground">
                Só imóveis disponíveis. Imóvel sem preço ou sem quartos informados não aparece quando a busca pede isso.
              </p>
            </>
          ) : (
            <p className="text-sm">Preencha o que o cliente procura para ver os imóveis que combinam.</p>
          )
        }
      </RecordBlock>
      <p className="text-sm text-muted-foreground">O Imobflix não avisa o cliente.</p>
    </RecordSection>
  );
}

function PropertyRow({ property, search }: { property: MatchingProperty; search: PropertySearch }) {
  const { city, code, district, id, is_for_rent, is_for_sale, title } = property;
  const purpose = is_for_sale && is_for_rent ? "sale_and_rent" : is_for_sale ? "sale" : "rent";
  return (
    <li tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0">
      <p>
        <Link href={`/imoveis/${id}`} className="text-primary underline wrap-anywhere">
          {title}
        </Link>
      </p>
      <p className="wrap-anywhere tabular-nums">{[code, ...propertyPrices({ ...property, purpose })].join(" · ")}</p>
      <p className="wrap-anywhere">{[district, city].filter(Boolean).join(", ")}</p>
      <MatchReasons reasons={reasonsOfProperty(search, property)} />
    </li>
  );
}
