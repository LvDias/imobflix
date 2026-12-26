"use client";

import { useRef, useState } from "react";
import { MaskedValue, SensitiveField } from "@/components/shared/sensitive-field";
import { documentLabels } from "@/components/shared/document-number";
import { useRows } from "@/components/shared/record-rows";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { formatZipCode } from "@/components/shared/zip-code";
import { Button } from "@/components/ui/button";
import { formatDay } from "@/features/customers/shared/components/dates";
import { documentLocked, tooManyReveals, useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { useDocumentLock, type DataBlock } from "@/features/customers/shared/api/use-ownership";
import { sourceLabels } from "@/features/customers/shared/components/lead-sources";
import { legalBasisLabels, maritalStatusLabels } from "@/features/customers/shared/components/personal-labels";
import type { Person } from "@/features/customers/shared/components/privacy-slots";
import { ReachLinks } from "@/features/customers/shared/components/reach-links";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useLostDocuments } from "@/features/customers/shared/components/use-lost-documents";
import { Value, Values } from "@/features/customers/shared/components/values";
import { revealField, type Contact } from "../api/use-contacts";
import { ChangedByOthers, changesOf } from "./changed-by-others";
import { ContactTags } from "./contact-tags";
import {
  AddressForm,
  ContactForm,
  DocumentsForm,
  PersonalForm,
  ProfileForm,
  taxDocumentType,
  type NumberField,
} from "./data-forms";
import { SiteConsents } from "./site-consents";
import { SectionSheet, type SectionFormProps } from "./section-form";

type Section = { id: string; title: string; contact: Contact; onMerge?: (other: Person) => void };

// What another person changed takes the place of the usual words of the closed row, as its warning.
const usualSummary = (contact: Contact, blocks: DataBlock[], summary: string) =>
  changesOf(contact, blocks).length > 0 ? undefined : summary;

function EditableSection({
  id,
  title,
  contact,
  form,
  summary,
  onEdit,
  sheet,
  headingRef,
  children,
}: Section & {
  form: (props: SectionFormProps) => React.ReactNode;
  summary: string | undefined;
  onEdit?: () => void;
  sheet?: { open: boolean; onOpenChange: (open: boolean) => void };
  headingRef?: React.Ref<HTMLHeadingElement>;
  children: React.ReactNode | ((edit: (opener: HTMLElement) => void) => React.ReactNode);
}) {
  const [ownOpen, setOwnOpen] = useState(false);
  const { open, onOpenChange: setOpen } = sheet ?? { open: ownOpen, onOpenChange: setOwnOpen };
  const editRef = useRef<HTMLButtonElement>(null);
  const [opener, setOpener] = useState<HTMLElement | null>(null);

  function show(button: HTMLElement) {
    setOpener(button);
    setOpen(true);
  }

  return (
    <RecordSection
      id={id}
      title={title}
      headingRef={headingRef}
      summary={summary}
      action={
        <Button
          ref={editRef}
          variant="outline"
          className="h-11 md:h-9"
          onClick={(event) => {
            onEdit?.();
            show(event.currentTarget);
          }}
        >
          Editar{" "}<span className="sr-only">{title}</span>
        </Button>
      }
    >
      {typeof children === "function" ? children(show) : children}
      <SectionSheet
        title={`Editar ${title}`}
        contact={contact}
        open={open}
        onOpenChange={setOpen}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          // The sheet to ask for an erasure may have opened in its place.
          if (document.activeElement?.closest("[role=dialog]")) return;
          if (opener?.isConnected) opener.focus();
          else editRef.current?.focus();
        }}
      >
        {form}
      </SectionSheet>
    </RecordSection>
  );
}

export function ContactSection(section: Section) {
  const { contact_type, name, whatsapp, email } = section.contact;
  return (
    <EditableSection
      {...section}
      summary={usualSummary(
        section.contact,
        ["name", "whatsapp", "email"],
        whatsapp ? (email ? "Telefone e e-mail" : "Telefone") : "Falta o WhatsApp",
      )}
      form={(props) => <ContactForm {...props} />}
    >
      <ChangedByOthers contact={section.contact} blocks={["name", "whatsapp", "email"]} headingId={section.id} />
      <Values>
        <Value label={contact_type === "company" ? "Nome da empresa" : "Nome"}>{name}</Value>
        <Value label="WhatsApp">{formatInternationalPhone(whatsapp)}</Value>
        <Value label="E-mail">{email}</Value>
      </Values>
      {whatsapp && <ReachLinks name={name} phone={whatsapp} />}
    </EditableSection>
  );
}

export function DocumentsSection(section: Section) {
  const { contact } = section;
  const canSeeDocuments = useCanSeeDocuments();
  const { isLocked } = useDocumentLock(contact.origin);
  // Closing the row hides a shown number again: the field starts over, masked.
  const isOpen = useRows()?.isOpen(section.id);
  const [first, setFirst] = useState<NumberField>();
  const [saves, setSaves] = useState(0);
  const [open, setOpen] = useState(false);
  const sheet = { open, onOpenChange: setOpen };
  const onTyped = useLostDocuments(sheet);
  const company = contact.contact_type === "company";
  const documentLabel = documentLabels[taxDocumentType(contact)];
  const numbers = [
    { name: "document" as const, label: documentLabel, saved: contact.document, locked: isLocked },
    ...(company ? [] : [{ name: "rg" as const, label: "RG", saved: contact.rg, locked: false }]),
  ];
  // Which numbers are kept, never one of them nor its end.
  const kept = numbers.filter(({ saved }) => saved).map(({ label }) => `${label} guardado`);
  const summary = usualSummary(contact, ["document", "rg"], kept.join(" · ") || "Nada informado");

  if (!canSeeDocuments) {
    return (
      <RecordSection
        id={section.id}
        title={section.title}
        summary={numbers.some(({ saved }) => saved) ? kept.join(" · ") : "Nada informado"}
      >
        <Values>
          {numbers.map(({ name, label, saved }) => (
            <Value key={name} label={label}>
              {saved && <MaskedValue saved={saved} />}
            </Value>
          ))}
          {!company && <Value label="Órgão emissor">{contact.rg_issuer}</Value>}
        </Values>
        <p className="text-sm text-muted-foreground">Você não tem acesso aos documentos.</p>
      </RecordSection>
    );
  }
  return (
    <EditableSection
      {...section}
      summary={summary}
      onEdit={() => setFirst(undefined)}
      sheet={sheet}
      form={(props) => (
        <DocumentsForm
          {...props}
          first={first}
          locked={isLocked}
          onTyped={onTyped}
          onSaved={() => {
            setSaves(saves + 1);
            props.onSaved();
          }}
          onMerge={
            section.onMerge &&
            ((other) => {
              props.onSaved();
              section.onMerge?.(other);
            })
          }
        />
      )}
    >
      {(edit) => (
        <>
          <ChangedByOthers
            contact={contact}
            blocks={["document", "rg"]}
            headingId={section.id}
            onRestored={() => setSaves(saves + 1)}
          />
          {numbers.map(({ name, label, saved, locked }) =>
            saved ? (
              <SensitiveField
                key={name}
                recordId={`${contact.id} ${saves} ${saved.ending} ${isOpen}`}
                name={name}
                label={label}
                saved={saved}
                reveal={revealField(contact.id, name)}
                tooManyReveals={tooManyReveals}
                editing={false}
                onEdit={
                  locked
                    ? undefined
                    : (opener) => {
                        setFirst(name);
                        edit(opener);
                      }
                }
                help={locked ? documentLocked : undefined}
                onCancel={() => {}}
              >
                {() => null}
              </SensitiveField>
            ) : (
              <div key={name} className="space-y-2">
                <Values>
                  <Value label={label}>{null}</Value>
                </Values>
                {locked && <p className="text-sm text-muted-foreground">{documentLocked}</p>}
              </div>
            ),
          )}
          {!company && (
            <Values>
              <Value label="Órgão emissor">{contact.rg_issuer}</Value>
            </Values>
          )}
        </>
      )}
    </EditableSection>
  );
}

// Of a section with none of its data: one line, and not one for each field, before the follow-ups and the deals on a phone.
const nothingSaved = <p className="text-sm text-muted-foreground">Nada informado.</p>;

export function PersonalSection(section: Section) {
  const { birth_date, age, marital_status, profession } = section.contact;
  const years = typeof age === "number" && `${age} ${age === 1 ? "ano" : "anos"}`;
  return (
    <EditableSection
      {...section}
      summary={usualSummary(
        section.contact,
        ["birth_date", "marital_status", "profession"],
        birth_date || marital_status || profession ? "Informado" : "Nada informado",
      )}
      form={(props) => <PersonalForm {...props} />}
    >
      <ChangedByOthers contact={section.contact} blocks={["birth_date", "marital_status", "profession"]} headingId={section.id} />
      {birth_date || marital_status || profession ? (
        <Values>
          <Value label="Nascimento">{birth_date && [formatDay(birth_date), years].filter(Boolean).join(" · ")}</Value>
          <Value label="Estado civil">{marital_status && maritalStatusLabels[marital_status]}</Value>
          <Value label="Profissão">{profession}</Value>
        </Values>
      ) : (
        nothingSaved
      )}
    </EditableSection>
  );
}

export function AddressSection(section: Section) {
  const { zip_code, street, number, complement, district, city, state } = section.contact;
  const hasAddress = [zip_code, street, number, complement, district, city, state].some(Boolean);
  // Closed, only the district and the city.
  const near = [district, city].filter(Boolean).join(", ") || (hasAddress ? "Informado" : "Nada informado");
  return (
    <EditableSection
      {...section}
      summary={usualSummary(section.contact, ["address"], near)}
      form={(props) => <AddressForm {...props} />}
    >
      <ChangedByOthers contact={section.contact} blocks={["address"]} headingId={section.id} />
      {hasAddress ? (
        <Values>
          <Value label="CEP">{zip_code && formatZipCode(zip_code)}</Value>
          <Value label="Rua">{street}</Value>
          <Value label="Número">{number}</Value>
          <Value label="Complemento">{complement}</Value>
          <Value label="Bairro">{district}</Value>
          <Value label="Cidade">{city}</Value>
          <Value label="Estado (UF)">{state}</Value>
        </Values>
      ) : (
        nothingSaved
      )}
    </EditableSection>
  );
}

export function ProfileSection(section: Section) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { profiles, labels, source, first_contact_on, legal_basis, external_reference, notes } = section.contact;
  return (
    <EditableSection
      {...section}
      headingRef={headingRef}
      summary={[source ? sourceLabels[source] : "Origem não informada", notes && "tem anotações"].filter(Boolean).join(" · ")}
      form={(props) => <ProfileForm {...props} />}
    >
      <Values>
        <Value label="Perfis">{profiles.length > 0 && <ContactTags profiles={profiles} labels={[]} />}</Value>
        <Value label="Etiquetas">
          {labels.length > 0 ? <ContactTags profiles={[]} labels={labels} /> : "Nenhuma"}
        </Value>
        <Value label="Origem">{source ? sourceLabels[source] : "Não informada"}</Value>
        <Value label="Primeiro contato em">{formatDay(first_contact_on)}</Value>
        <Value label="Base legal">
          {legalBasisLabels[legal_basis]}
          <SiteConsents contactId={section.contact.id} headingRef={headingRef} />
        </Value>
        {external_reference && <Value label="Referência importada">{external_reference}</Value>}
        <Value label="Anotações" wide>
          {notes}
        </Value>
      </Values>
    </EditableSection>
  );
}
