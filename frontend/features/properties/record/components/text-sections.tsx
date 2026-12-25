"use client";

import { nothingYet } from "@/components/shared/record-rows";
import { usePropertyWrites } from "../../shared/api/use-properties";
import { EditableSection, type SectionProps } from "./editable-section";
import { LongText, LongTextForm } from "./long-text";
import type { PropertyFormProps } from "./property-form";

export function DescriptionSection(props: SectionProps) {
  return (
    <EditableSection {...props} Form={DescriptionForm} summary={props.property.description ? "Preenchida" : nothingYet}>
      <LongText>{props.property.description}</LongText>
    </EditableSection>
  );
}

function DescriptionForm({ property, ...props }: PropertyFormProps) {
  const { reload, update } = usePropertyWrites();
  return (
    <LongTextForm
      {...props}
      name="description"
      label="Descrição"
      help="Não escreva nome, telefone nem o número do imóvel."
      max={5_000}
      saved={property.description}
      warnsOfPrice
      onGone={() => void reload(property.id).catch(() => {})}
      save={(description) => update(property, { description })}
    />
  );
}

export function NotesSection(props: SectionProps) {
  return (
    <EditableSection {...props} Form={NotesForm} summary={props.property.private_notes ? "Preenchidas" : nothingYet}>
      <p className="text-sm text-muted-foreground">Só quem pode editar os imóveis desta conta lê.</p>
      <LongText>{props.property.private_notes}</LongText>
    </EditableSection>
  );
}

function NotesForm({ property, ...props }: PropertyFormProps) {
  const { reload, update } = usePropertyWrites();
  return (
    <LongTextForm
      {...props}
      name="private_notes"
      label="Anotações internas"
      help="Não escreva senhas nem códigos de alarme aqui. Só quem pode editar os imóveis desta conta lê."
      max={2_000}
      saved={property.private_notes}
      onGone={() => void reload(property.id).catch(() => {})}
      save={(private_notes) => update(property, { private_notes })}
    />
  );
}
