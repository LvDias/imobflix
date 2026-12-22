"use client";

import type { UseQueryResult } from "@tanstack/react-query";
import { ExternalLink } from "lucide-react";
import { useRef, useState } from "react";
import { FormField } from "@/components/shared/form-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { CheckboxList } from "@/components/shared/checkbox-list";
import { LabelBadge, type CustomerLabel } from "./label-badge";
import { LoadFailure } from "./load-failure";
import { LoadingRows } from "./loading-rows";

const searchFrom = 8;
const searchKey = (text: string) =>
  text
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .trim();

export function LabelPicker({
  query: { data: labels, isFetching, isLoadingError, refetch },
  value,
  onChange,
}: {
  query: Pick<UseQueryResult<CustomerLabel[]>, "data" | "isFetching" | "isLoadingError" | "refetch">;
  value: string[];
  onChange: (labelIds: string[]) => void;
}) {
  const groupRef = useRef<HTMLFieldSetElement>(null);
  const [search, setSearch] = useState("");
  const searchable = labels !== undefined && labels.length >= searchFrom;
  const shown = searchable ? labels.filter(({ name }) => searchKey(name).includes(searchKey(search))) : labels;
  return (
    <FieldSet ref={groupRef} tabIndex={-1} className="gap-2">
      <FieldLegend variant="label" className="mb-1">
        Etiquetas (opcional)
      </FieldLegend>
      {isLoadingError && (
        <LoadFailure
          retrying={isFetching}
          onRetry={() => {
            groupRef.current?.focus();
            void refetch();
          }}
        />
      )}
      {!labels && !isLoadingError && <LoadingRows />}
      {searchable && (
        <FormField label="Buscar etiqueta">
          {(control) => (
            <Input
              {...control}
              type="search"
              autoComplete="off"
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") event.preventDefault();
              }}
            />
          )}
        </FormField>
      )}
      <p role="status" className="text-sm text-muted-foreground empty:sr-only">
        {labels?.length === 0 && "Nenhuma etiqueta criada."}
        {searchable && shown?.length === 0 && "Nenhuma etiqueta encontrada."}
      </p>
      {shown && (
        <CheckboxList
          options={shown.map((label) => ({ id: label.id, label: <LabelBadge label={label} /> }))}
          value={value}
          onChange={onChange}
        />
      )}
      <a
        href="/configuracoes/funil#etiquetas"
        target="_blank"
        rel="noopener"
        aria-label="Gerenciar etiquetas (abre em nova aba)"
        className="inline-flex min-h-11 w-fit items-center gap-1 text-sm text-primary underline"
      >
        Gerenciar etiquetas
        <ExternalLink className="size-4" aria-hidden />
      </a>
    </FieldSet>
  );
}
