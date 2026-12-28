"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Check } from "lucide-react";
import Link from "next/link";
import { useRef } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import type { z } from "zod";
import { FormField } from "@/components/shared/form-field";
import { photoLate } from "@/components/shared/listing-copy/copy-fields";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Textarea } from "@/components/ui/textarea";
import { useSiteWrites, type MySite } from "../api/use-my-site";
import { lookSchema } from "../schemas/site";
import type { Broker } from "./broker";
import { SettingForm, type FormPlace } from "./setting-form";
import { accents } from "./words";

const colors = Object.keys(accents) as MySite["accent"][];
const photoChoices = [
  {
    value: "yes",
    label: "Usar no site",
    description: "Vamos fazer uma cópia sem os dados que o celular grava na foto, como o local.",
  },
  { value: "no", label: "Não usar ainda" },
];

export function LookForm({ site, broker, ...place }: FormPlace & { site: MySite; broker: Broker }) {
  const { update, usePortrait: savePortrait } = useSiteWrites();
  // The colour may be saved and the photo refused: the next try goes on from there.
  const saved = useRef(site);
  const form = useForm<z.input<typeof lookSchema>, unknown, z.output<typeof lookSchema>>({
    resolver: zodResolver(lookSchema),
    defaultValues: {
      accent: site.accent,
      portrait: site.portrait ? "yes" : "no",
      headline: site.headline ?? "",
    },
  });
  const { control, register } = form;
  const { errors } = form.formState;
  const accent = useWatch({ control, name: "accent" });
  // What "Usar no site" shows: the copy that is there, until "Usar a nova" of the page.
  const photo = site.portrait?.images[0]?.url ?? broker.photo_url;

  async function save({ headline, portrait, ...values }: z.output<typeof lookSchema>) {
    const { version, whatsapp } = saved.current;
    const before = saved.current;
    if (before.accent !== values.accent || (before.headline ?? "") !== headline) {
      saved.current = await update({ version, whatsapp: whatsapp ? `+${whatsapp}` : null, headline: headline || null, ...values });
    }
    const isUsed = portrait === "yes";
    if (isUsed !== Boolean(saved.current.portrait)) {
      saved.current = await savePortrait({ version: saved.current.version, is_used: isUsed });
    }
  }

  return (
    <SettingForm {...place} form={form} isSaved save={save}>
      <FieldSet className="gap-2">
        <FieldLegend variant="label" className="mb-3">
          Cor do site
        </FieldLegend>
        <div className="grid grid-cols-3 gap-x-2 gap-y-4 sm:grid-cols-5 large-text:grid-cols-2">
          {colors.map((option) => (
            <label key={option} className="relative flex flex-col items-center gap-2 text-sm">
              <input type="radio" value={option} className="peer sr-only" {...register("accent")} />
              <span
                style={{ backgroundColor: accents[option].color }}
                className="grid size-11 place-items-center rounded-md border border-input text-label-foreground outline-offset-2 peer-checked:outline-2 peer-checked:outline-foreground peer-focus-visible:outline-4 peer-focus-visible:outline-ring peer-checked:[&>svg]:block"
              >
                <Check className="hidden size-5" aria-hidden />
              </span>
              {accents[option].name}
            </label>
          ))}
        </div>
      </FieldSet>
      <Example name={broker.professional_name ?? "Seu nome"} color={accents[accent].color} />
      {broker.photo_url || site.portrait ? (
        <Controller
          control={control}
          name="portrait"
          render={({ field: { onChange, ...field } }) => (
            <div className="space-y-3">
              <RadioField {...field} legend="Foto" help={photoLate} options={photoChoices} onValueChange={onChange} className="gap-0" />
              {/* The browser asks the storage directly: the image cache of Next would keep a copy. */}
              {/* eslint-disable-next-line @next/next/no-img-element */}
              {photo && <img src={photo} alt="Foto para o site" className="size-20 rounded-md object-cover" />}
            </div>
          )}
        />
      ) : (
        <div className="space-y-2 text-sm">
          <p className="font-semibold">Foto</p>
          <p>Falta a foto no seu perfil.</p>
          <ProfileLink step="identificacao">Ir para o perfil</ProfileLink>
        </div>
      )}
      <FormField
        label="Frase de abertura (opcional)"
        help="Exemplo: Ajudo famílias a encontrar a casa certa em Goiânia."
        error={errors.headline?.message}
      >
        {(field) => <Textarea {...field} {...register("headline")} rows={2} autoComplete="off" />}
      </FormField>
      <div className="space-y-2 text-sm">
        <p className="font-semibold">Apresentação</p>
        <p className="whitespace-pre-line wrap-anywhere">{broker.presentation || "Ainda sem apresentação no seu perfil."}</p>
        <ProfileLink step="apresentacao">Editar no perfil</ProfileLink>
      </div>
    </SettingForm>
  );
}

export function ProfileLink({ step, children }: { step: string; children: React.ReactNode }) {
  return (
    <Button asChild variant="outline" className="h-11 md:h-9">
      <Link href={`/configuracoes/perfil?etapa=${step}`}>{children}</Link>
    </Button>
  );
}

// Always light, as the site is.
function Example({ name, color }: { name: string; color: string }) {
  return (
    <div className="space-y-2 text-sm">
      <p className="font-semibold">Como vai ficar</p>
      <div aria-hidden className="flex flex-wrap items-center gap-x-4 gap-y-2 border bg-white p-4 text-neutral-900 wrap-anywhere">
        <span className="font-semibold">{name}</span>
        <span className="px-3 py-1.5 font-semibold text-white" style={{ backgroundColor: color }}>
          Pedir contato
        </span>
        <span className="underline" style={{ color }}>
          Ver imóveis
        </span>
      </div>
    </div>
  );
}
