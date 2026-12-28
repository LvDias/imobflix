"use client";

import { nothingYet } from "@/components/shared/record-rows";
import { LongText, LongTextForm } from "../../record/components/long-text";
import { useDevelopmentWrites } from "../api/use-developments";
import { EditableSection, type DevelopmentFormProps, type SectionProps } from "./editable-section";

export function DescriptionSection(props: SectionProps) {
  return (
    <EditableSection {...props} Form={DescriptionForm} summary={props.development.description ? "Preenchida" : nothingYet}>
      <LongText>{props.development.description}</LongText>
    </EditableSection>
  );
}

function DescriptionForm({ record, ...props }: DevelopmentFormProps) {
  const { reload, update } = useDevelopmentWrites();
  return (
    <LongTextForm
      {...props}
      name="description"
      label="Descrição"
      help="Não escreva nome nem telefone de ninguém."
      max={5_000}
      saved={record.description}
      warnsOfPrice
      onGone={() => void reload(record.id).catch(() => {})}
      save={(description) => update(record, { description })}
    />
  );
}

export function NotesSection(props: SectionProps) {
  return (
    <EditableSection {...props} Form={NotesForm} summary={props.development.private_notes ? "Preenchidas" : nothingYet}>
      <p className="text-sm text-muted-foreground">Só quem pode editar os imóveis desta conta lê.</p>
      <LongText>{props.development.private_notes}</LongText>
    </EditableSection>
  );
}

function NotesForm({ record, ...props }: DevelopmentFormProps) {
  const { reload, update } = useDevelopmentWrites();
  return (
    <LongTextForm
      {...props}
      name="private_notes"
      label="Anotações internas"
      help="Não escreva sobre clientes aqui: isto não é apagado quando um cliente é anonimizado. Só quem pode editar os imóveis desta conta lê."
      max={2_000}
      saved={record.private_notes}
      onGone={() => void reload(record.id).catch(() => {})}
      save={(private_notes) => update(record, { private_notes })}
    />
  );
}
