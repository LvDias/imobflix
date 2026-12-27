"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";
import { DocumentField } from "@/components/shared/document-field";
import { documentLabels, type DocumentType } from "@/components/shared/document-number";
import { FormField } from "@/components/shared/form-field";
import { SensitiveField } from "@/components/shared/sensitive-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { reveal } from "../api/use-profile";
import { identificationSchema } from "../schemas/steps";
import { FieldsGroup } from "./fields-group";
import { PhotoField, PublicPhoto } from "./photo-field";
import { purposes } from "./purposes";
import { StepForm, type StepProps } from "./step-form";
import { neededToPublish } from "./steps";

export function IdentificationStep(props: StepProps) {
  const { public: shown, private: own } = props.profile;
  const savedType: DocumentType = own.document?.type === "cnpj" ? "cnpj" : "cpf";
  const form = useForm({
    resolver: zodResolver(identificationSchema),
    defaultValues: {
      full_name: own.full_name ?? "",
      professional_name: shown.professional_name ?? "",
      document_type: savedType,
      document: own.document ? null : "",
    },
  });
  const { clearErrors, control, formState, register, setValue } = form;
  const { errors } = formState;
  const documentType = useWatch({ control, name: "document_type" });
  const document = useWatch({ control, name: "document" });

  function changeDocument(type: DocumentType, value: string | null) {
    setValue("document_type", type, { shouldDirty: true });
    setValue("document", value, { shouldDirty: true });
    clearErrors("document");
  }

  return (
    <StepForm
      {...props}
      step="identification"
      form={form}
      compared={["full_name", "professional_name", "document"]}
      change={({ full_name, professional_name, document_type, document }, version) => ({
        step: "identification",
        body: {
          version,
          full_name,
          professional_name,
          document: document === null ? undefined : document ? { type: document_type, value: document } : null,
        },
      })}
    >
      <FieldsGroup title="Nos seus anúncios" visibility="public">
        <FormField
          label="Nome profissional"
          help="Como você aparece nos anúncios."
          error={errors.professional_name?.message}
        >
          {(field) => <Input {...field} {...register("professional_name")} autoComplete="off" />}
        </FormField>
        <PhotoField
          kind="photo"
          name="photo"
          label="Foto de perfil"
          help={neededToPublish}
          saved={Boolean(shown.photo_url)}
        >
          {shown.photo_url && <PublicPhoto url={shown.photo_url} />}
        </PhotoField>
      </FieldsGroup>
      <FieldsGroup title="Só para você" visibility="private">
        <FormField label="Nome completo" error={errors.full_name?.message}>
          {(field) => <Input {...field} {...register("full_name")} autoComplete="name" />}
        </FormField>
        <SensitiveField
          label={documentLabels[savedType]}
          recordId="profile"
          name="document"
          reveal={() => reveal("document")}
          saved={own.document}
          editing={document !== null}
          onEdit={() => changeDocument(savedType, "")}
          onCancel={() => changeDocument(savedType, null)}
          help={purposes.document}
        >
          {(autoFocus) => (
            <div className="space-y-4">
              <FieldSet className="gap-0">
                <FieldLegend variant="label" className="mb-1">
                  Tipo de documento
                </FieldLegend>
                <RadioGroup
                  value={documentType}
                  onValueChange={(type) => changeDocument(type === "cnpj" ? "cnpj" : "cpf", "")}
                  aria-label="Tipo de documento"
                  className="gap-0 md:grid-cols-2"
                >
                  <Label className="min-h-11 font-normal">
                    <RadioGroupItem value="cpf" />
                    Pessoa física (CPF)
                  </Label>
                  <Label className="min-h-11 font-normal">
                    <RadioGroupItem value="cnpj" />
                    Pessoa jurídica (CNPJ)
                  </Label>
                </RadioGroup>
              </FieldSet>
              <FormField
                label={documentLabels[documentType]}
                help={`${purposes.document} ${neededToPublish}`}
                error={errors.document?.message}
              >
                {(field) => (
                  <DocumentField
                    {...field}
                    {...register("document")}
                    documentType={documentType}
                    autoFocus={autoFocus}
                  />
                )}
              </FormField>
            </div>
          )}
        </SensitiveField>
      </FieldsGroup>
    </StepForm>
  );
}
