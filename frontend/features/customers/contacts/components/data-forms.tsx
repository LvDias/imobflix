"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ExternalLink } from "lucide-react";
import { useEffect, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import type { z } from "zod";
import { DateField } from "@/components/shared/date-field";
import type { DocumentType } from "@/components/shared/document-number";
import { FormField } from "@/components/shared/form-field";
import { formatZipCode } from "@/components/shared/zip-code";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { revealField } from "@/features/customers/shared/api/contact-record";
import { useLabels } from "@/features/customers/shared/api/use-labels";
import { AddressFields } from "@/features/customers/shared/components/address-fields";
import { RgField, RgIssuerField, TaxDocumentField } from "@/features/customers/shared/components/identity-fields";
import { legalBasisLabels, maritalStatusLabels } from "@/features/customers/shared/components/personal-labels";
import type { Person } from "@/features/customers/shared/components/privacy-slots";
import { useTyped, type OnTyped } from "@/features/customers/shared/components/use-lost-documents";
import { addressSchema, type AddressValues } from "@/features/customers/shared/schemas/identity";
import { ApiError } from "@/lib/api/client";
import { findByDocument, useContactWrites, type Contact } from "../api/use-contacts";
import {
  contactSchema,
  documentsSchema,
  personalSchema,
  profileSchema,
} from "../schemas/contact";
import { EmailField, NameField, WhatsappField } from "./person-fields";
import { LabelsField, NotesField, ProfilesField, SourceField } from "./profile-fields";
import { changedHelp, changedText, SavedText } from "@/features/customers/shared/components/changed-text";
import { SectionForm, type SectionFormProps } from "./section-form";

export type NumberField = "document" | "rg";

export function taxDocumentType({ contact_type, document }: Contact): DocumentType {
  return document?.type ?? (contact_type === "company" ? "cnpj" : "cpf");
}

function LabelOptions({ labels }: { labels: Record<string, string> }) {
  return Object.entries(labels).map(([value, label]) => (
    <NativeSelectOption key={value} value={value}>
      {label}
    </NativeSelectOption>
  ));
}

export function ContactForm(props: SectionFormProps) {
  const { contact_type, name, whatsapp, email } = props.contact;
  const form = useForm({
    resolver: zodResolver(contactSchema),
    defaultValues: { name, whatsapp, email: email ?? "" },
  });
  return (
    <SectionForm {...props} form={form} toChange={({ email, ...values }) => ({ ...values, email: email || null })}>
      <NameField company={contact_type === "company"} />
      <WhatsappField />
      <EmailField />
    </SectionForm>
  );
}

export function DocumentsForm({
  first,
  locked,
  onMerge,
  onTyped,
  ...props
}: SectionFormProps & {
  first?: NumberField;
  locked?: boolean;
  onMerge?: (other: Person) => void;
  onTyped: OnTyped;
}) {
  const { contact } = props;
  const type = taxDocumentType(contact);
  const company = contact.contact_type === "company";
  const [owner, setOwner] = useState<{ id: string; name: string; document: string }>();
  const form = useForm({
    resolver: zodResolver(documentsSchema(type)),
    defaultValues: {
      document: locked || (contact.document && first !== "document") ? null : "",
      rg: contact.rg && first !== "rg" ? null : "",
      rg_issuer: contact.rg_issuer ?? "",
    },
  });
  useTyped(form.formState, onTyped);
  const document = useWatch({ control: form.control, name: "document" });
  const taken = owner?.document === document ? owner : undefined;

  async function findOwner(error: unknown) {
    if (!(error instanceof ApiError) || error.status !== 422 || error.detail?.field !== "document") return;
    const typed = form.getValues("document");
    const found = typed ? await findByDocument(typed).catch(() => undefined) : undefined;
    if (typed && found && found.id !== contact.id) setOwner({ id: found.id, name: found.name, document: typed });
  }

  return (
    <SectionForm
      {...props}
      form={form}
      onRefused={findOwner}
      toChange={({ document, rg, rg_issuer }) => ({
        document: document === null ? undefined : document ? { type, value: document } : null,
        ...(!company && { rg: rg === null ? undefined : rg || null, rg_issuer: rg_issuer || null }),
      })}
    >
      <TaxDocumentField
        documentType={type}
        locked={locked}
        recordId={contact.id}
        saved={contact.document}
        reveal={revealField(contact.id, "document")}
        error={
          taken ? (
            <>
              Este documento já está em outro cadastro:{" "}
              <a
                href={`/clientes/${taken.id}`}
                target="_blank"
                rel="noopener"
                aria-label={`${taken.name} (abre em nova aba)`}
                className="inline-flex items-center gap-1 underline"
              >
                {taken.name}
                <ExternalLink className="size-3.5 shrink-0" aria-hidden />
              </a>
            </>
          ) : undefined
        }
      />
      {taken && onMerge && (
        <Button type="button" variant="outline" className="h-11 md:h-9" onClick={() => onMerge(taken)}>
          Unir cadastros
        </Button>
      )}
      {!company && (
        <>
          <RgField recordId={contact.id} saved={contact.rg} reveal={revealField(contact.id, "rg")} />
          <RgIssuerField />
        </>
      )}
    </SectionForm>
  );
}

export function PersonalForm(props: SectionFormProps) {
  const { birth_date, marital_status, profession } = props.contact;
  const form = useForm<z.input<typeof personalSchema>>({
    resolver: zodResolver(personalSchema),
    defaultValues: {
      birth_date: birth_date ?? "",
      marital_status: marital_status ?? "",
      profession: profession ?? "",
    },
  });
  const { control, formState, register } = form;
  return (
    <SectionForm
      {...props}
      form={form}
      toChange={({ birth_date, marital_status, profession }) => ({
        birth_date: birth_date || null,
        marital_status: marital_status || null,
        profession: profession || null,
      })}
    >
      <Controller
        control={control}
        name="birth_date"
        render={({ field }) => (
          <DateField {...field} label="Nascimento (opcional)" error={formState.errors.birth_date?.message} />
        )}
      />
      <FormField label="Estado civil (opcional)" error={formState.errors.marital_status?.message}>
        {(control) => (
          <NativeSelect {...control} {...register("marital_status")}>
            <NativeSelectOption value="">Não informado</NativeSelectOption>
            <LabelOptions labels={maritalStatusLabels} />
          </NativeSelect>
        )}
      </FormField>
      <FormField label="Profissão (opcional)" error={formState.errors.profession?.message}>
        {(control) => <Input {...control} {...register("profession")} autoComplete="off" />}
      </FormField>
    </SectionForm>
  );
}

const addressNames = ["zip_code", "street", "number", "complement", "district", "city", "state"] as const;

function mapAddress<Value>(value: (name: keyof AddressValues) => Value) {
  return Object.fromEntries(addressNames.map((name) => [name, value(name)])) as Record<keyof AddressValues, Value>;
}

export function AddressForm(props: SectionFormProps) {
  const { contact } = props;
  const form = useForm({
    resolver: zodResolver(addressSchema),
    defaultValues: { ...mapAddress((name) => contact[name] ?? ""), zip_code: formatZipCode(contact.zip_code ?? "") },
  });
  return (
    <SectionForm {...props} form={form} toChange={(values) => mapAddress((name) => values[name] || null)}>
      <p className="text-sm text-muted-foreground">Preencha só o que você tiver. Nada aqui é obrigatório.</p>
      <AddressFields />
    </SectionForm>
  );
}

export function ProfileForm(props: SectionFormProps) {
  const { id, profiles, labels, source, first_contact_on, legal_basis, notes } = props.contact;
  const { changeLabels } = useContactWrites();
  const { data: existing } = useLabels();
  const saved = labels.map((label) => label.id);
  const form = useForm<z.input<typeof profileSchema>>({
    resolver: zodResolver(profileSchema),
    defaultValues: { profiles, labels: saved, source: source ?? "", first_contact_on, legal_basis, notes: notes ?? "" },
  });
  const { control, formState, register, setFocus, setValue } = form;
  const { kept } = props;
  const changed = kept && changedText(kept.before, notes);
  useEffect(() => {
    if (!kept) return;
    setValue("notes", kept.typed, { shouldDirty: true });
    setFocus("notes");
  }, [kept, setFocus, setValue]);
  const { notes: hasTyped, ...others } = formState.dirtyFields;
  const loses = Object.values(others).some(Boolean);
  return (
    <SectionForm
      {...props}
      form={form}
      // A list or a choice comes from what was read again: put back, it would undo what the other place did.
      onReload={() => props.onReload(!hasTyped ? undefined : { typed: form.getValues("notes"), before: kept ? kept.before : notes })}
      keepsTyped={hasTyped && (loses ? "As anotações que você digitou continuam aqui. As outras mudanças serão perdidas." : true)}
      saveFirst={async ({ labels: chosen }) => {
        // Leaves out what was deleted meanwhile, but only a list that arrived can tell.
        const exists = (id: string) => !existing || existing.some((label) => label.id === id);
        const add = chosen.filter((label) => !saved.includes(label) && exists(label));
        const remove = saved.filter((label) => !chosen.includes(label));
        if (add.length + remove.length > 0) await changeLabels(id, { add, remove });
      }}
      toChange={({ profiles, source, first_contact_on, legal_basis, notes }) => ({
        profiles,
        first_contact_on,
        legal_basis,
        source: source || null,
        notes: notes || null,
      })}
    >
      <ProfilesField />
      <LabelsField />
      <SourceField />
      <Controller
        control={control}
        name="first_contact_on"
        render={({ field }) => (
          <DateField {...field} label="Primeiro contato em" error={formState.errors.first_contact_on?.message} />
        )}
      />
      <FormField
        label="Base legal"
        help="Por que você pode guardar estes dados (LGPD)."
        error={formState.errors.legal_basis?.message}
      >
        {(control) => (
          <NativeSelect {...control} {...register("legal_basis")}>
            <LabelOptions labels={legalBasisLabels} />
          </NativeSelect>
        )}
      </FormField>
      <NotesField help={changed && changedHelp(changed)} />
      <SavedText changed={changed} />
    </SectionForm>
  );
}
