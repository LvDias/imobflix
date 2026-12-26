"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ExternalLink, Info } from "lucide-react";
import { useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { nothingYet } from "@/components/shared/record-rows";
import { SensitiveField } from "@/components/shared/sensitive-field";
import { useLostReading } from "@/components/shared/use-lost-reading";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useCanChangeProperty } from "@/features/customers/shared/api/use-property-access";
import { tooManyReveals, useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useDocumentSheet, type DocumentSheet } from "@/features/customers/shared/components/use-lost-documents";
import {
  findRegistryNumber,
  revealRegistryNumber,
  usePropertyWrites,
  useRegistryNumber,
  type Property,
  type PropertyMatch,
  type RegistryNumber,
} from "../api/use-property";
import { registryNumberSchema } from "../schemas/property";
import { PropertyForm, PropertySheet, type PropertyFormProps } from "./property-form";

type Section = { id: string; title: string; property: Property };

export function RegistryNumberSection(section: Section) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const editing = useDocumentSheet(headingRef);
  return useCanSeeDocuments() ? (
    <RegistryNumberBlock {...section} headingRef={headingRef} editing={editing} />
  ) : null;
}

const endingOf = (masked: string) => masked.slice(masked.lastIndexOf("•") + 1);

function RegistryNumberBlock({
  property,
  headingRef,
  editing,
  ...section
}: Section & { headingRef: React.RefObject<HTMLHeadingElement | null>; editing: DocumentSheet }) {
  const query = useRegistryNumber(property);
  useLostReading(editing, Boolean(query.data), headingRef);
  const canEdit = useCanChangeProperty(property);
  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      summary={query.data && (query.data.masked ? "Informada" : nothingYet)}
    >
      <RecordBlock query={query} headingRef={headingRef} what="a matrícula">
        {(data) => (
          <>
            {data.masked ? (
              <SensitiveField
                recordId={`${property.id} ${data.property_version}`}
                name="registry_number"
                label="Número da matrícula"
                saved={{ ending: endingOf(data.masked) }}
                reveal={() => revealRegistryNumber(property.id)}
                tooManyReveals={tooManyReveals}
                editing={false}
                onEdit={canEdit ? editing.show : undefined}
                onCancel={() => {}}
              >
                {() => null}
              </SensitiveField>
            ) : (
              <p className="text-sm text-muted-foreground">Nenhuma matrícula informada.</p>
            )}
            {!data.masked && canEdit && (
              <Button
                variant="outline"
                className="h-11 w-fit md:h-9"
                onClick={(event) => editing.show(event.currentTarget)}
              >
                Informar matrícula
              </Button>
            )}
            <PropertySheet
              title="Editar Matrícula"
              data={data}
              reload={async () => (await query.refetch({ throwOnError: true })).data}
              control={editing}
            >
              {(props) => <RegistryNumberForm {...props} property={property} />}
            </PropertySheet>
          </>
        )}
      </RecordBlock>
    </RecordSection>
  );
}

function RegistryNumberForm({
  start,
  property,
  ...props
}: PropertyFormProps<RegistryNumber> & { property: Property }) {
  const { setRegistryNumber } = usePropertyWrites(property);
  const [matches, setMatches] = useState<PropertyMatch[]>([]);
  const form = useForm({ resolver: zodResolver(registryNumberSchema), defaultValues: { registry_number: "" } });
  const { formState, getValues, register } = form;

  async function isNew(number: string) {
    if (!number || matches.length > 0) return true;
    const typed = getValues("registry_number");
    const found = await findRegistryNumber(property.id, number);
    if (getValues("registry_number") !== typed) return false;
    setMatches(found);
    return found.length === 0;
  }

  return (
    <PropertyForm
      {...props}
      form={form}
      recordId={property.id}
      notice="Dados salvos."
      submitLabel={matches.length > 0 ? "Salvar mesmo assim" : undefined}
      before={({ registry_number }) => isNew(registry_number)}
      save={({ registry_number }) => setRegistryNumber(start.property_version, registry_number)}
    >
      <FormField
        label="Número da matrícula"
        help={start.masked ? "Se você salvar em branco, a matrícula atual será apagada." : undefined}
        error={formState.errors.registry_number?.message}
      >
        {(control) => (
          <Input
            {...control}
            {...register("registry_number", { onChange: () => setMatches([]) })}
            autoComplete="off"
            spellCheck={false}
          />
        )}
      </FormField>
      {matches.length > 0 && (
        <div ref={focusOnMount} tabIndex={-1}>
          <Alert role="note">
            <Info aria-hidden />
            <AlertDescription className="text-foreground">
              <p className="font-semibold">Este imóvel já está cadastrado?</p>
              <ul className="space-y-2">
                {matches.map(({ id, code, title }) => (
                  <li key={id} className="wrap-anywhere">
                    <a href={`/imoveis/${id}`} target="_blank" rel="noopener" className="text-primary underline">
                      {code}, {title}
                      <ExternalLink className="ml-1 inline size-3.5" aria-hidden />
                      <span className="sr-only"> (abre em nova aba)</span>
                    </a>
                    . Mesma matrícula.
                  </li>
                ))}
              </ul>
            </AlertDescription>
          </Alert>
        </div>
      )}
    </PropertyForm>
  );
}
