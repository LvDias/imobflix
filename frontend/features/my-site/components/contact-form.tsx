"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import type { z } from "zod";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { FormField } from "@/components/shared/form-field";
import { InternationalPhoneField } from "@/components/shared/international-phone-field";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { useCurrentUser } from "@/lib/session";
import { useSiteWrites, type MySite, type SiteForm } from "../api/use-my-site";
import { canHideForm, consentToSave, contactSchema, suggestedConsent } from "../schemas/site";
import type { Broker } from "./broker";
import { SettingForm, type FormPlace } from "./setting-form";

type Contact = z.output<typeof contactSchema>;

export function ContactForm({
  site,
  siteForm,
  broker,
  ...place
}: FormPlace & { site: MySite; siteForm: SiteForm; broker: Broker }) {
  const { update, updateForm } = useSiteWrites();
  const { data: user } = useCurrentUser();
  // The two are saved apart: after one is refused, the next try goes on from what was saved.
  const saved = useRef({ site, siteForm });
  const isNew = siteForm.version === 0;
  const form = useForm<z.input<typeof contactSchema>, unknown, Contact>({
    resolver: zodResolver(contactSchema),
    defaultValues: {
      whatsapp: site.whatsapp ? `+${site.whatsapp}` : "",
      is_active: isNew || siteForm.is_active,
      consent_text: siteForm.consent_text ?? suggestedConsent(broker.professional_name ?? user?.name ?? ""),
      policy_url: siteForm.policy_url ?? "",
    },
  });
  const { control, register } = form;
  const { errors } = form.formState;
  const isActive = useWatch({ control, name: "is_active" });
  // Decided when it is turned off, so that a field does not leave while it is being corrected.
  const [mayHide, setMayHide] = useState(() => canHideForm(form.getValues()));

  async function savePhone({ whatsapp }: Contact) {
    const { accent, headline, version } = saved.current.site;
    if (whatsapp.slice(1) === (saved.current.site.whatsapp ?? "")) return;
    saved.current.site = await update({ version, accent, headline: headline ?? null, whatsapp: whatsapp || null });
  }

  async function saveForm(contact: Contact) {
    const { is_active, policy_url } = contact;
    const before = saved.current.siteForm;
    const consent = consentToSave(contact);
    const isSame =
      before.version > 0 &&
      before.is_active === is_active &&
      before.consent_text === consent &&
      (before.policy_url ?? "") === policy_url;
    if (isSame) return;
    saved.current.siteForm = await updateForm({
      version: before.version,
      is_active,
      consent_text: consent,
      policy_url: policy_url || null,
    });
  }

  // A site on always has one of the two: the one that stays is saved first.
  async function save(values: Contact) {
    if (values.whatsapp) {
      await savePhone(values);
      await saveForm(values);
    } else {
      await saveForm(values);
      await savePhone(values);
    }
  }

  return (
    <SettingForm {...place} form={form} isSaved={!isNew} save={save}>
      <Controller
        control={control}
        name="whatsapp"
        render={({ field, fieldState }) => (
          <InternationalPhoneField
            {...field}
            label="WhatsApp do site (opcional)"
            help="Este número aparece para qualquer pessoa. Pode ser diferente do celular do seu acesso."
            error={fieldState.error?.message}
          />
        )}
      />
      <div className="space-y-2">
        <Controller
          control={control}
          name="is_active"
          render={({ field: { onChange, value, ...field }, fieldState }) => (
            <CheckboxRow
              {...field}
              checked={value}
              onCheckedChange={(checked) => {
                setMayHide(canHideForm(form.getValues()));
                onChange(checked === true);
              }}
              error={fieldState.error?.message}
              label="Receber pedidos pelo formulário"
              hint={`Quem preencher vira um cartão em Novo. Avisamos em ${user?.email}, sem os dados da pessoa, no máximo a cada 15 minutos.`}
            />
          )}
        />
        {isActive && (
          <p className="pl-7 text-sm text-muted-foreground">
            Quem pedir para alugar também entra em Novo, sem a ligação com o imóvel. O nome do imóvel vai escrito no cartão.
          </p>
        )}
      </div>
      {(isActive || !mayHide) && (
        <>
          <FormField
            label="Texto da autorização"
            help={
              isNew
                ? "Quem preenche o formulário aceita este texto."
                : "Quem preenche o formulário aceita este texto. Quem já enviou continua com o texto que leu."
            }
            error={errors.consent_text?.message}
          >
            {(field) => <Textarea {...field} {...register("consent_text")} rows={6} />}
          </FormField>
          <FormField label="Endereço da sua política de privacidade (opcional)" error={errors.policy_url?.message}>
            {(field) => (
              <Input {...field} {...register("policy_url")} type="url" autoComplete="off" autoCapitalize="none" spellCheck={false} />
            )}
          </FormField>
        </>
      )}
    </SettingForm>
  );
}
