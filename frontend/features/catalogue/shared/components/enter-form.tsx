"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { z } from "zod";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { maybeDone } from "@/components/shared/failure-text";
import { invalidWhatsapp, isValidInternationalPhone } from "@/components/shared/international-phone";
import { InternationalPhoneField } from "@/components/shared/international-phone-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { SubmitButton } from "@/components/shared/submit-button";
import { useEnterCatalogue, type Participation } from "../api/use-catalogue";

// Of the text below, and never the number that the API gives: the person accepts what they read here, and the API refuses
// a page older than the rules. Change both together.
const shownRulesVersion = 1;
const rules = [
  "Não anuncie um imóvel de outro corretor sem combinar com quem captou.",
  "Não copie o catálogo nem passe os dados a quem não participa.",
  "Use o endereço liberado só para o motivo do pedido e não repasse.",
  "Fale com o proprietário só por meio de quem captou.",
  "Ofereça só imóveis com autorização assinada que permita outros corretores.",
];

const schema = z.object({
  whatsapp: z.string().refine(isValidInternationalPhone, invalidWhatsapp),
  accepted: z.boolean().refine((accepted) => accepted, "Marque para continuar."),
});
type Values = z.infer<typeof schema>;

export function EnterForm({ participation, onSend }: { participation: Participation; onSend: () => void }) {
  const { enter, reload } = useEnterCatalogue();
  const rulesId = useId();
  const form = useForm<Values>({
    resolver: zodResolver(schema),
    defaultValues: { whatsapp: participation.partner_whatsapp ?? "", accepted: false },
  });
  const { errors, isSubmitting } = form.formState;
  const [failure, setFailure] = useState<Error>();

  async function save({ whatsapp }: Values) {
    setFailure(undefined);
    onSend();
    try {
      await enter.mutateAsync({
        version: participation.version,
        partner_whatsapp: whatsapp,
        accepted_rules_version: shownRulesVersion,
      });
    } catch (error) {
      if (showFieldFailure(form, error, { partner_whatsapp: "whatsapp", accepted_rules_version: "accepted" })) return;
      if (error instanceof Error) setFailure(error);
    }
  }

  return (
    <form noValidate onSubmit={form.handleSubmit(save)} className="max-w-xl space-y-6">
      {typeof participation.accepted_rules_version !== "number" && (
        <p className="text-sm">Encontre imóveis de outros corretores e ofereça os seus. Nada seu aparece até você escolher.</p>
      )}
      {failure && (
        <SaveFailure
          error={failure}
          keepsTyped
          onReload={reload}
          unconfirmed={maybeDone(failure, "você entrou no catálogo", "toque de novo em Entrar no catálogo")}
        />
      )}
      <Controller
        control={form.control}
        name="whatsapp"
        render={({ field }) => (
          <InternationalPhoneField
            {...field}
            label="WhatsApp para parceiros"
            help="Um corretor só vê este número quando você pede ou libera um endereço."
            error={errors.whatsapp?.message}
          />
        )}
      />
      <div className="space-y-3">
        <h3 id={rulesId} className="font-semibold">
          Regras do catálogo
        </h3>
        <ol aria-labelledby={rulesId} className="list-decimal space-y-2 pl-5 text-sm">
          {rules.map((rule) => (
            <li key={rule}>{rule}</li>
          ))}
        </ol>
        <Controller
          control={form.control}
          name="accepted"
          render={({ field: { onChange, value, ...field } }) => (
            <CheckboxRow
              {...field}
              label="Li e aceito as regras do catálogo."
              checked={value}
              onCheckedChange={(checked) => onChange(checked === true)}
              error={errors.accepted?.message}
            />
          )}
        />
      </div>
      <SubmitButton pending={isSubmitting} pendingLabel="Entrando…">
        Entrar no catálogo
      </SubmitButton>
    </form>
  );
}
