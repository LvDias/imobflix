"use client";

import { Plus } from "lucide-react";
import { useEffect, useImperativeHandle, useRef, useState } from "react";
import { FormField } from "@/components/shared/form-field";
import { LoadFailure } from "@/components/shared/load-failure";
import { LoadingRows } from "@/components/shared/loading-rows";
import { staysOutOfAddress } from "@/components/shared/private-search";
import { propertyPrices } from "@/components/shared/property-text";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { usePropertyPermissions, type PropertySummary } from "../../shared/api/use-properties";
import { dealUseOf } from "../../shared/fields";
import { counted } from "../../shared/format";
import { categoryLabels, hasSale, statuses } from "../../shared/options";
import { usePropertySearch } from "../api/use-property-search";

type Picked = {
  id: string;
  code: string;
  title: string;
  use: "residential" | "commercial" | null;
  type: string;
  sale_price_cents: number | null;
};

const refusal = "Busque pelo título, pelo código ou pelo condomínio, sem CPF nem CNPJ.";

function resultText(total: number) {
  if (total === 0) return "Nenhum imóvel encontrado.";
  return counted(total, "imóvel encontrado.", "imóveis encontrados.");
}

export function PropertySearch({
  onPick,
  error,
  ref,
}: {
  onPick: (property: Picked) => void;
  error?: string;
  ref?: React.Ref<HTMLInputElement>;
}) {
  const inputRef = useRef<HTMLInputElement>(null);
  const [typed, setTyped] = useState("");
  const [text, setText] = useState("");
  const { canWrite } = usePropertyPermissions();
  const wanted = typed.trim();
  const enough = [...wanted].length >= 2;
  const refused = enough && staysOutOfAddress(wanted);
  const searching = enough && !refused;
  const query = usePropertySearch(text, searching && text === wanted);
  const settled = text === wanted && !query.isFetching;
  const rows = query.data?.rows;

  useImperativeHandle<HTMLInputElement | null, HTMLInputElement | null>(ref, () => inputRef.current);

  useEffect(() => {
    const timer = setTimeout(() => setText(enough ? wanted : ""), 300);
    return () => clearTimeout(timer);
  }, [enough, wanted]);

  return (
    <div className="space-y-2">
      <FormField
        label="Buscar imóvel por título, código ou condomínio"
        help="Digite pelo menos 2 letras ou números."
        error={error}
      >
        {(control) => (
          <Input
            {...control}
            ref={inputRef}
            type="search"
            autoComplete="off"
            value={typed}
            onChange={(event) => setTyped(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") event.preventDefault();
            }}
          />
        )}
      </FormField>
      <p role="status" className="text-sm text-muted-foreground empty:sr-only">
        {refused && refusal}
        {searching && settled && query.data && resultText(query.data.total)}
      </p>
      {searching && query.isError && (
        <LoadFailure
          retrying={query.isFetching}
          onRetry={() => {
            inputRef.current?.focus();
            void query.refetch();
          }}
        >
          Não foi possível buscar.
        </LoadFailure>
      )}
      {searching && !query.isError && !rows && <LoadingRows />}
      {searching && !query.isError && rows && rows.length > 0 && (
        <ul aria-label="Imóveis encontrados" aria-busy={!settled} className="divide-y rounded-md border">
          {rows.map((property) => (
            <li key={property.id}>
              <Row property={property} onPick={onPick} />
            </li>
          ))}
        </ul>
      )}
      {canWrite && (
        <Button asChild variant="outline" className="h-11 md:h-9">
          <a href="/imoveis?novo=1" target="_blank" rel="noopener">
            <Plus aria-hidden />
            Cadastrar imóvel
            <span className="sr-only"> (abre em nova aba)</span>
          </a>
        </Button>
      )}
    </div>
  );
}

const rowClass = "flex min-h-11 w-full flex-col items-start gap-1 rounded-md px-3 py-2 text-left text-sm";

function Row({ property, onPick }: { property: PropertySummary; onPick: (property: Picked) => void }) {
  const { category, code, district, id, purpose, sale_price_cents, status, title } = property;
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
  if (!hasSale(purpose)) {
    return (
      <div className={rowClass}>
        {content}
        <span>Só para locação. Ainda não dá para ligar.</span>
      </div>
    );
  }
  return (
    <button
      type="button"
      className={`${rowClass} hover:bg-accent hover:text-accent-foreground`}
      onClick={() =>
        onPick({
          id,
          code,
          title,
          use: dealUseOf(category),
          type: categoryLabels[category],
          sale_price_cents: sale_price_cents ?? null,
        })
      }
    >
      {content}
    </button>
  );
}
