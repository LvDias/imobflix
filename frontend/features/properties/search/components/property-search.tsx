"use client";

import { propertyPrices } from "@/components/shared/property-text";
import { StatusBadge } from "@/components/shared/status-badge";
import { propertiesKey, type PropertySummary } from "../../shared/api/use-properties";
import { dealUseOf } from "../../shared/fields";
import { counted } from "../../shared/format";
import { categoryLabels, hasSale, statuses } from "../../shared/options";
import { findProperties } from "../api/find-properties";
import { maxResults, pickableClass, resultClass, SearchBox, type SearchProps } from "./search-box";

type Picked = {
  id: string;
  code: string;
  title: string;
  use: "residential" | "commercial" | null;
  type: string;
  sale_price_cents: number | null;
  listing: PropertySummary["listing"];
};

function resultText(total: number) {
  if (total === 0) return "Nenhum imóvel encontrado.";
  return counted(total, "imóvel encontrado.", "imóveis encontrados.");
}

export function PropertySearch({ onPick, takesRent = false, ...props }: SearchProps<Picked> & { takesRent?: boolean }) {
  return (
    <SearchBox
      {...props}
      label="Buscar imóvel por título, bairro ou código"
      listLabel="Imóveis encontrados"
      refusal="Aqui não dá para buscar por CPF ou CNPJ. Busque por título, bairro ou código, como IM-0042."
      resultText={resultText}
      register={{ href: "/imoveis?novo=1", label: "Cadastrar imóvel" }}
      queryKey={propertiesKey}
      find={(text, signal) => findProperties(text, maxResults, signal)}
    >
      {(property) => <Row property={property} takesRent={takesRent} onPick={onPick} />}
    </SearchBox>
  );
}

function Row({
  property,
  takesRent,
  onPick,
}: {
  property: PropertySummary;
  takesRent: boolean;
  onPick: (property: Picked) => void;
}) {
  const { category, code, district, id, listing, purpose, sale_price_cents, status, title } = property;
  const content = (
    <>
      <span className="line-clamp-2 font-semibold wrap-anywhere">{title}</span>
      <span className="text-muted-foreground wrap-anywhere tabular-nums">
        {code} · {district}
      </span>
      <span className="tabular-nums">{propertyPrices(property).join(" · ") || "Preço não informado"}</span>
      <StatusBadge status={statuses[status]} />
    </>
  );
  if (!takesRent && !hasSale(purpose)) {
    return (
      <div className={resultClass}>
        {content}
        <span>Só para locação. Registre a locação na ficha do imóvel.</span>
      </div>
    );
  }
  return (
    <button
      type="button"
      className={pickableClass}
      onClick={() =>
        onPick({
          id,
          code,
          title,
          use: dealUseOf(category),
          type: categoryLabels[category],
          sale_price_cents: sale_price_cents ?? null,
          listing,
        })
      }
    >
      {content}
    </button>
  );
}
