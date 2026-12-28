"use client";

import { useQueries, useQueryClient } from "@tanstack/react-query";
import { Printer } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { businessDate } from "@/components/shared/business-date";
import { CopyButton } from "@/components/shared/copy-button";
import { FormField } from "@/components/shared/form-field";
import { useLeaveSheetFor } from "@/components/shared/form-sheet";
import { refusalOf } from "@/components/shared/use-refused-record";
import { Button } from "@/components/ui/button";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { contactKey, readContact } from "@/features/customers/shared/api/contact-record";
import {
  templateKindLabels,
  templatesKey,
  useContractTemplate,
  useContractTemplates,
  useHasExtraFields,
  type ListedTemplate,
} from "@/features/customers/shared/api/use-contract-templates";
import { useCanManagePrivacy, useCanSeeDocuments } from "@/features/customers/shared/api/use-privacy-access";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { unknownFields } from "@/features/customers/shared/schemas/template-fields";
import type { Deal } from "../api/use-deal";
import { usePropertyAddress } from "../api/use-property-address";
import { contactsToRead, fillTemplate, numbersToReveal, propertyToRead, type FilledPiece } from "./fill-template";
import { PrintCopy } from "./print-copy";
import { ProtectedNumbers } from "./protected-numbers";

export function TemplateSheet({ deal }: { deal: Deal }) {
  const topRef = useRef<HTMLDivElement>(null);
  const templates = useContractTemplates();
  return (
    <div ref={topRef} tabIndex={-1} className="space-y-6">
      <RecordBlock query={templates} headingRef={topRef} what="os modelos">
        {(list) => (list.length === 0 ? <NoTemplates /> : <ChosenTemplate deal={deal} templates={list} />)}
      </RecordBlock>
    </div>
  );
}

const templatesPath = "/configuracoes/modelos";

function NoTemplates() {
  const router = useRouter();
  const leaveFor = useLeaveSheetFor();
  const canEdit = useCanManagePrivacy();
  if (!canEdit) return <p className="text-sm">Nenhum modelo ainda. O titular ou um administrador cria em Configurações.</p>;
  return (
    <div className="space-y-4">
      <p className="text-sm">Nenhum modelo ainda. Cole um texto seu e troque os dados pelos campos.</p>
      <Button asChild variant="outline" className="h-11 md:h-9">
        <Link
          href={templatesPath}
          onClick={(event) => {
            event.preventDefault();
            leaveFor(() => router.push(templatesPath));
          }}
        >
          Criar um modelo
        </Link>
      </Button>
    </div>
  );
}

function ChosenTemplate({ deal, templates }: { deal: Deal; templates: ListedTemplate[] }) {
  const [chosen, setChosen] = useState("");
  const [revealed, setRevealed] = useState<Readonly<Record<string, string | undefined>>>({});
  const id = templates.some((template) => template.id === chosen) ? chosen : "";
  const queryClient = useQueryClient();
  const template = useContractTemplate(id);
  const isGone = refusalOf(template.error) === "gone";

  // Removed meanwhile: the list read again no longer offers it.
  useEffect(() => {
    if (isGone) void queryClient.invalidateQueries({ queryKey: templatesKey, exact: true });
  }, [isGone, queryClient]);

  function choose({ target }: React.ChangeEvent<HTMLSelectElement>) {
    setChosen(target.value);
    setRevealed({});
  }

  // Closing takes this away with the sheet. A page left behind stays in the memory, and must not keep a number.
  useLayoutEffect(() => () => setRevealed({}), []);

  return (
    <>
      <FormField label="Modelo">
        {(control) => (
          <NativeSelect {...control} value={id} onChange={choose}>
            <NativeSelectOption value="">Escolha um modelo</NativeSelectOption>
            {templates.map(({ id, name, kind }) => (
              <NativeSelectOption key={id} value={id}>
                {`${name} (${templateKindLabels[kind]})`}
              </NativeSelectOption>
            ))}
          </NativeSelect>
        )}
      </FormField>
      {id && template.isLoadingError && (
        <LoadFailure retrying={template.isFetching} onRetry={() => void template.refetch()}>
          Não foi possível carregar o modelo.
        </LoadFailure>
      )}
      {id && template.isPending && <LoadingRows />}
      {id && template.data && (
        <Filled
          key={id}
          deal={deal}
          text={template.data.text}
          revealed={revealed}
          onReveal={(key, value) => setRevealed((before) => ({ ...before, [key]: value }))}
        />
      )}
    </>
  );
}

function Filled({
  deal,
  text,
  revealed,
  onReveal,
}: {
  deal: Deal;
  text: string;
  revealed: Readonly<Record<string, string | undefined>>;
  onReveal: (key: string, value: string | undefined) => void;
}) {
  const canSeeDocuments = useCanSeeDocuments();
  const hasExtraFields = useHasExtraFields();
  const ids = contactsToRead(text, deal);
  const propertyId = propertyToRead(text, deal, hasExtraFields);
  const address = usePropertyAddress(propertyId);
  const contactReadings = useQueries({
    queries: ids.map((id) => ({
      queryKey: contactKey(id),
      queryFn: ({ signal }: { signal: AbortSignal }) => readContact(id, signal),
    })),
  });
  const readings = [...contactReadings, ...(propertyId ? [address] : [])];
  const failed = readings.filter((reading) => (reading.isError && !refusalOf(reading.error)) || (reading.isPending && reading.isPaused));
  if (failed.length > 0) {
    return (
      <LoadFailure
        retrying={failed.some(({ isFetching }) => isFetching)}
        onRetry={() => failed.forEach(({ refetch }) => void refetch())}
      >
        {failed.every((reading) => reading === address)
          ? "Não foi possível carregar o endereço do imóvel."
          : "Não foi possível carregar os dados dos clientes."}
      </LoadFailure>
    );
  }
  if (readings.some(({ isPending }) => isPending)) return <LoadingRows rows={6} />;

  const contacts = new Map(ids.map((id, index) => [id, (!contactReadings[index].isError && contactReadings[index].data) || null]));
  const propertyAddress = (!address.isError && address.data) || null;
  const filling = { deal, contacts, propertyAddress, hasExtraFields, revealed, canSeeDocuments, today: businessDate() };
  const pieces = fillTemplate(text, filling);
  const numbers = numbersToReveal(text, filling);
  const blanks = pieces.filter((piece) => piece.is === "blank").length;
  const unknown = unknownFields(text, hasExtraFields);
  const plain = pieces.map((piece) => piece.text).join("");

  return (
    <>
      {numbers.length > 0 && <ProtectedNumbers numbers={numbers} revealed={revealed} onChange={onReveal} />}
      <section aria-labelledby="texto-preenchido" className="space-y-3">
        <h3 id="texto-preenchido" className="text-sm font-semibold">
          Texto preenchido
        </h3>
        <div role="status" className="space-y-1 text-sm">
          {blanks === 0 && unknown.length === 0 && <p>Nenhum campo em branco.</p>}
          {blanks === 1 && <p>1 campo em branco, marcado no texto.</p>}
          {blanks > 1 && <p>{`${blanks} campos em branco, marcados no texto.`}</p>}
          {unknown.length > 0 && (
            <p className="wrap-anywhere">
              {`${unknown.length === 1 ? "Este campo não existe e sai" : "Estes campos não existem e saem"} como no modelo: ${unknown.join(", ")}`}
            </p>
          )}
        </div>
        <FilledText pieces={pieces} className="rounded-md border p-4 text-sm leading-relaxed" />
        <p className="text-sm text-muted-foreground">
          Leia tudo antes de usar. O Imobflix não confere se este texto serve para o caso. O texto preenchido não fica
          guardado no Imobflix.
        </p>
        <div className="flex flex-wrap gap-2">
          <CopyButton key={plain} text={plain}>
            Copiar texto
          </CopyButton>
          <Button type="button" variant="outline" className="h-11 w-full md:h-9 md:w-auto" onClick={() => window.print()}>
            <Printer aria-hidden />
            Imprimir
          </Button>
        </div>
      </section>
      <PrintCopy>
        <FilledText pieces={pieces} />
      </PrintCopy>
    </>
  );
}

function FilledText({ pieces, className = "" }: { pieces: FilledPiece[]; className?: string }) {
  return (
    <div className={`wrap-anywhere whitespace-pre-wrap ${className}`}>
      {pieces.map(({ text, is }, index) => {
        if (is === "blank") {
          return (
            <mark key={index} className="rounded-sm bg-muted font-medium text-foreground">
              {text}
            </mark>
          );
        }
        return (
          <span key={index} data-revealed={is === "revealed" || undefined}>
            {text}
          </span>
        );
      })}
    </div>
  );
}
