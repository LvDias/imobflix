"use client";

import { SlidersHorizontal } from "lucide-react";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { FormField } from "@/components/shared/form-field";
import { FormSheet } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { staysOutOfAddress } from "@/features/customers/shared/components/private-search";
import { mine, nobody, sortLabels, sourceFilters, type DealAddress } from "./use-deal-address";

const optionsOf = <Option extends string>(labels: Record<Option, string>) => Object.entries(labels) as [Option, string][];

const refuseDocument = (text: string) =>
  staysOutOfAddress(text) ? "Busque pelo nome do cliente. CPF e CNPJ não entram nesta busca." : undefined;

export function DealFilters({
  deals,
  searchRef,
  open,
  onOpenChange,
}: {
  deals: DealAddress;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  searchRef: React.RefObject<HTMLInputElement | null>;
}) {
  const { address, setAddress, chosen, clearChosen } = deals;
  const buttonRef = useRef<HTMLButtonElement>(null);
  return (
    <div className="flex items-end gap-3 large-text:flex-wrap lg:max-xl:contents">
      <div className="min-w-0 flex-1 large-text:basis-full">
        <TypedFilter
          ref={searchRef}
          label="Buscar por cliente"
          value={address.busca}
          refuse={refuseDocument}
          onChange={(busca) => void setAddress({ busca: busca || null, pagina: null })}
        />
      </div>
      <Button ref={buttonRef} variant="outline" className="h-11 self-start mt-7 large-text:mt-0 md:h-9 lg:hidden" onClick={() => onOpenChange(true)}>
        <SlidersHorizontal aria-hidden />
        {chosen > 0 ? `Filtros (${chosen})` : "Filtros"}
      </Button>
      <div className="hidden flex-4 grid-flow-col auto-cols-fr items-start gap-3 lg:grid lg:max-xl:order-last lg:max-xl:basis-full">
        <Choices deals={deals} />
      </div>
      <FormSheet
        title="Filtros"
        open={open}
        onOpenChange={onOpenChange}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          buttonRef.current?.focus();
        }}
      >
        <Choices deals={deals} />
        <div className="flex flex-col gap-2">
          <Button className="h-11" onClick={() => onOpenChange(false)}>
            Ver resultados
          </Button>
          <Button
            variant="outline"
            className="h-11"
            onClick={() => {
              void clearChosen();
              onOpenChange(false);
            }}
          >
            Limpar filtros
          </Button>
        </div>
      </FormSheet>
    </div>
  );
}

function Choices({ deals: { address, setAddress, options, failed, showsList } }: { deals: DealAddress }) {
  const others = options.members?.filter(({ is_current_user }) => !is_current_user) ?? [];
  return (
    <>
      <Choice
        label="Responsável"
        all="Todos"
        value={address.responsavel}
        failed={failed.members}
        options={[[mine, "Eu"], ...others.map(({ id, name }) => [id, name] as const), [nobody, "Sem responsável"]]}
        onChange={(responsavel) => void setAddress({ responsavel, pagina: null })}
      />
      <Choice
        label="Etiqueta"
        all="Todas"
        value={address.etiqueta}
        failed={failed.labels}
        options={options.labels?.map(({ id, name }) => [id, name] as const) ?? []}
        onChange={(etiqueta) => void setAddress({ etiqueta, pagina: null })}
      />
      <Choice
        label="Origem"
        all="Todas"
        value={address.origem}
        options={optionsOf(sourceFilters)}
        onChange={(origem) => void setAddress({ origem, pagina: null })}
      />
      <TypedFilter
        label="Imóvel"
        value={address.imovel}
        onChange={(imovel) => void setAddress({ imovel: imovel || null, pagina: null })}
      />
      {showsList && (
        <Choice
          label="Etapa"
          all="Todas"
          value={address.etapa}
          failed={failed.stages}
          options={options.stages?.map(({ id, name }) => [id, name] as const) ?? []}
          onChange={(etapa) => void setAddress({ etapa, pagina: null })}
        />
      )}
    </>
  );
}

function Choice<Option extends string>({
  label,
  all,
  value,
  options,
  failed = false,
  onChange,
}: {
  label: string;
  all: string;
  value: Option | null;
  options: (readonly [Option, string])[];
  failed?: boolean;
  onChange: (value: Option | null) => void;
}) {
  return (
    <FormField label={label}>
      {(control) => (
        <NativeSelect
          {...control}
          value={value ?? ""}
          onChange={(event) => onChange(options.find(([option]) => option === event.target.value)?.[0] ?? null)}
        >
          <NativeSelectOption value="">{all}</NativeSelectOption>
          {value && !options.some(([option]) => option === value) && (
            <NativeSelectOption value={value}>{failed ? "Não carregado" : "Carregando…"}</NativeSelectOption>
          )}
          {options.map(([option, name]) => (
            <NativeSelectOption key={option} value={option}>
              {name}
            </NativeSelectOption>
          ))}
        </NativeSelect>
      )}
    </FormField>
  );
}

export function SortChoice({ deals: { address, setAddress } }: { deals: DealAddress }) {
  return (
    <div className="sm:w-56">
      <FormField label="Ordenar por">
        {(control) => (
          <NativeSelect
            {...control}
            value={address.ordem}
            onChange={(event) => {
              const ordem = optionsOf(sortLabels).find(([sort]) => sort === event.target.value)?.[0];
              void setAddress({ ordem: ordem ?? null, pagina: null });
            }}
          >
            {optionsOf(sortLabels).map(([sort, name]) => (
              <NativeSelectOption key={sort} value={sort}>
                {name}
              </NativeSelectOption>
            ))}
          </NativeSelect>
        )}
      </FormField>
    </div>
  );
}

function TypedFilter({
  label,
  value,
  refuse,
  onChange,
  ref,
}: {
  label: string;
  value: string;
  refuse?: (text: string) => string | undefined;
  onChange: (text: string) => void;
  ref?: React.Ref<HTMLInputElement>;
}) {
  const [typed, setTyped] = useState(value);
  const [applied, setApplied] = useState(value);
  if (value !== applied) {
    setApplied(value);
    setTyped(value);
  }
  const wanted = typed.trim();
  const refusal = refuse?.(wanted);
  const apply = useEffectEvent((text: string) => {
    setApplied(text);
    onChange(text);
  });

  useEffect(() => {
    if (wanted === applied || refusal) return;
    const timer = setTimeout(() => apply(wanted), 300);
    return () => clearTimeout(timer);
  }, [applied, refusal, wanted]);

  return (
    <FormField label={label} error={refusal}>
      {(control) => (
        <Input
          {...control}
          ref={ref}
          type="search"
          autoComplete="off"
          maxLength={200}
          value={typed}
          onChange={(event) => setTyped(event.target.value)}
        />
      )}
    </FormField>
  );
}
