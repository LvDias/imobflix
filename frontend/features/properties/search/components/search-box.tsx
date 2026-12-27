"use client";

import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { Plus } from "lucide-react";
import { useEffect, useImperativeHandle, useRef, useState } from "react";
import { FormField } from "@/components/shared/form-field";
import { LoadFailure } from "@/components/shared/load-failure";
import { LoadingRows } from "@/components/shared/loading-rows";
import { staysOutOfAddress, withoutPersonalData } from "@/components/shared/private-search";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { usePropertyPermissions } from "../../shared/api/use-properties";

export const maxResults = 5;

export type SearchProps<Picked> = {
  initialText?: string;
  onPick: (picked: Picked) => void;
  error?: string;
  ref?: React.Ref<HTMLInputElement>;
};

// `children` draws one result: a button that chooses it, or why it cannot be chosen.
export function SearchBox<Row extends { id: string }>({
  label,
  listLabel,
  refusal,
  resultText,
  register,
  queryKey,
  find,
  children,
  initialText = "",
  error,
  ref,
}: {
  label: string;
  listLabel: string;
  // For who types a CPF or a CNPJ.
  refusal: string;
  resultText: (total: number) => string;
  register: { href: string; label: string };
  queryKey: readonly unknown[];
  find: (text: string, signal: AbortSignal) => Promise<{ total: number; rows: Row[] }>;
  children: (row: Row) => React.ReactNode;
  initialText?: string;
  error?: string;
  ref?: React.Ref<HTMLInputElement>;
}) {
  const inputRef = useRef<HTMLInputElement>(null);
  const [typed, setTyped] = useState(() => withoutPersonalData(initialText));
  const [text, setText] = useState("");
  const { canWrite } = usePropertyPermissions();
  const wanted = typed.trim();
  const enough = [...wanted].length >= 2;
  const refused = enough && staysOutOfAddress(wanted);
  const searching = enough && !refused;
  const query = useQuery({
    queryKey: [...queryKey, "search", text],
    queryFn: ({ signal }) => find(text, signal),
    enabled: searching && text === wanted,
    placeholderData: keepPreviousData,
    gcTime: 0,
  });
  const settled = text === wanted && !query.isFetching;
  const rows = query.data?.rows;

  useImperativeHandle<HTMLInputElement | null, HTMLInputElement | null>(ref, () => inputRef.current);

  useEffect(() => {
    const timer = setTimeout(() => setText(enough ? wanted : ""), 300);
    return () => clearTimeout(timer);
  }, [enough, wanted]);

  return (
    <div className="space-y-2">
      <FormField label={label} help="Digite pelo menos 2 letras ou números." error={error}>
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
        <ul aria-label={listLabel} aria-busy={!settled} className="divide-y rounded-md border">
          {rows.map((row) => (
            <li key={row.id}>{children(row)}</li>
          ))}
        </ul>
      )}
      {canWrite && (
        <Button asChild variant="outline" className="h-11 md:h-9">
          <a href={register.href} target="_blank" rel="noopener">
            <Plus aria-hidden />
            {register.label}{" "}
            <span className="sr-only">(abre em nova aba)</span>
          </a>
        </Button>
      )}
    </div>
  );
}

export const resultClass = "flex min-h-11 w-full flex-col items-start gap-1 rounded-md px-3 py-2 text-left text-sm";
export const pickableClass = `${resultClass} hover:bg-accent hover:text-accent-foreground`;
