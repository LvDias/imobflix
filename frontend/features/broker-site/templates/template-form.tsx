"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { ArrowDown, ArrowUp, Building2, Eye, ImageOff, Images, UserRound } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { Controller, useForm, useWatch, type FieldErrors, type UseFormReturn } from "react-hook-form";
import { BlockField } from "@/components/shared/block-field";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { focusOnMount } from "@/components/shared/failure-text";
import { ClosedSection } from "@/components/shared/folded-section";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, isUnconfirmed, useAfterSuccess, useLateFailure } from "@/components/shared/form-sheet";
import { FormSteps, useFormSteps } from "@/components/shared/form-steps";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { DraftPreview } from "../preview/draft-preview";
import { keyOf, templatesQuery, useSaveTemplate, type OwnTemplate, type Template } from "./api";
import {
  accentNames,
  maxName,
  move,
  partNames,
  shownParts,
  sizeNames,
  templateSchema,
  toDraft,
  toValues,
  withChanges,
  type Part,
  type TemplateValues,
} from "./draft";
import { PhotoChoice } from "./photo-choice";
import { AccentDrawing, HighlightsDrawing, TemplateDrawing } from "./template-drawing";
import { target, UseTemplate } from "./use-template";
import { openingInHighlights } from "./words";

const maybeSaved = "Não deu para confirmar se o modelo foi salvo. Confira na lista antes de repetir.";
const lostTexts = {
  deleted: "Este modelo foi apagado. Se você salvar, ele vira um modelo novo.",
  unreadable: "Não deu para ler como este modelo está agora. Se você salvar, ele vira um modelo novo.",
};
const showing = { shouldDirty: true } as const;

type Form = UseFormReturn<TemplateValues>;
type StepProps = { form: Form; values: TemplateValues };
type AnyTemplate = Pick<OwnTemplate, "name" | "look"> & { accent?: OwnTemplate["accent"] };

function StartStep({ form, templates, accent }: { form: Form; templates: { ready: Template[]; own: OwnTemplate[] }; accent: OwnTemplate["accent"] }) {
  const all: AnyTemplate[] = [...templates.ready, ...templates.own];
  const optionOf = (template: AnyTemplate) => ({
    value: keyOf(template.look.from),
    label: template.name,
    drawing: <TemplateDrawing look={template.look} accent={template.accent ?? accent} />,
  });
  return (
    <BlockField
      {...form.register("start", {
        onChange: (event: React.ChangeEvent<HTMLInputElement>) => {
          const chosen = all.find(({ look }) => keyOf(look.from) === event.target.value);
          if (!chosen) return;
          const next = toValues(chosen.look, chosen.accent ?? accent, form.getValues("name"), event.target.value);
          for (const field of Object.keys(next) as (keyof TemplateValues)[]) {
            if (field !== "start") form.setValue(field, next[field], showing);
          }
        },
      })}
      legend="Modelo"
      groups={[
        { label: templates.own.length ? "Prontos" : undefined, options: templates.ready.map(optionOf) },
        ...(templates.own.length ? [{ label: "Seus modelos", options: templates.own.map(optionOf) }] : []),
      ]}
    />
  );
}

const switches: { part: Part; hint: string }[] = [
  { part: "search", hint: "Para procurar por bairro, tipo e preço. Aparece com 4 imóveis ou mais no site." },
  { part: "highlights", hint: "Os imóveis que você escolheu para o começo do site." },
  { part: "about", hint: "A apresentação do seu perfil." },
  { part: "areas", hint: "As cidades e os bairros do seu perfil." },
];

function PartsStep({ form, values: { hidden } }: StepProps) {
  return (
    <div className="space-y-4">
      {switches.map(({ part, hint }) => (
        <CheckboxRow
          key={part}
          label={partNames[part]}
          hint={hint}
          checked={!hidden.includes(part)}
          onCheckedChange={(isShown) =>
            form.setValue("hidden", isShown ? hidden.filter((one) => one !== part) : [...hidden, part], showing)
          }
        />
      ))}
      <p className="text-sm">Sempre aparecem: seu nome e CRECI, o contato e os avisos.</p>
    </div>
  );
}

function OrderStep({ form, values }: StepProps) {
  const id = useId();
  const [said, setSaid] = useState("");
  const shown = shownParts(values);
  // The opening is the first one.
  const total = shown.length + 1;
  const change = (part: Part, by: 1 | -1) => {
    const order = move(values, part, by);
    flushSync(() => {
      form.setValue("order", order, showing);
      setSaid(`${partNames[part]}, ${shownParts({ ...values, order }).indexOf(part) + 2} de ${total}`);
    });
    // Moving the row takes the focus from it, and at an end the button that was pressed is not there any more.
    const [same, other] = by < 0 ? ["up", "down"] : ["down", "up"];
    (document.getElementById(`${id}-${part}-${same}`) ?? document.getElementById(`${id}-${part}-${other}`))?.focus();
  };
  return (
    <>
      <ol className="divide-y border-y">
        <li className="py-2">
          <p className="text-sm font-semibold">Abertura</p>
          <p className="text-sm text-muted-foreground">Fica sempre no começo.</p>
        </li>
        {shown.map((part, index) => (
          <li key={part} className="flex min-h-15 flex-wrap items-center justify-between gap-2 py-2">
            <p className="text-sm font-semibold">{partNames[part]}</p>
            <div className="flex flex-wrap gap-2">
              {index > 0 && (
                <Button id={`${id}-${part}-up`} variant="outline" className="h-11" onClick={() => change(part, -1)}>
                  <ArrowUp aria-hidden />
                  Subir <span className="sr-only">{partNames[part]}</span>
                </Button>
              )}
              {index < shown.length - 1 && (
                <Button id={`${id}-${part}-down`} variant="outline" className="h-11" onClick={() => change(part, 1)}>
                  <ArrowDown aria-hidden />
                  Descer <span className="sr-only">{partNames[part]}</span>
                </Button>
              )}
            </div>
          </li>
        ))}
      </ol>
      <p role="status" className="sr-only">
        {said}
      </p>
    </>
  );
}

const sizes = Object.keys(sizeNames) as TemplateValues["size"][];

function SizeStep({ form }: { form: Form }) {
  return (
    <>
      <BlockField
        {...form.register("size")}
        legend="Tamanho"
        groups={[{ options: sizes.map((size) => ({ value: size, label: sizeNames[size], drawing: <HighlightsDrawing size={size} /> })) }]}
      />
      <Controller
        control={form.control}
        name="up_to"
        render={({ field: { onChange, ...field } }) => (
          <RadioField
            {...field}
            legend="Quantos"
            options={["3", "6"].map((value) => ({ value, label: `Até ${value}` }))}
            onValueChange={onChange}
          />
        )}
      />
    </>
  );
}

const accentKeys = Object.keys(accentNames) as TemplateValues["accent"][];
const sources = [
  { value: "portrait", label: "Minha foto", icon: UserRound },
  { value: "first_highlight", label: "Capa do primeiro destaque", icon: Images },
  { value: "photo", label: "Escolher de um imóvel", icon: Building2 },
  { value: "none", label: "Sem imagem", icon: ImageOff },
];
const places = [
  { legend: "Imagem da abertura", picture: "opening_picture", photo: "opening_key" },
  { legend: "Imagem da página Contato", picture: "contact_picture", photo: "contact_key" },
] as const;

function PicturesStep({ form, values, errors }: StepProps & { errors: FieldErrors<TemplateValues> }) {
  const hasHighlights = !values.hidden.includes("highlights");
  return (
    <>
      <BlockField
        {...form.register("accent")}
        legend="Cor"
        groups={[{ options: accentKeys.map((accent) => ({ value: accent, label: accentNames[accent], drawing: <AccentDrawing accent={accent} /> })) }]}
      />
      {places.map(({ legend, picture, photo }) => {
        // The home would have the same picture twice.
        const isTwice = picture === "opening_picture" && hasHighlights;
        return (
          <div key={picture} className="space-y-3">
            <BlockField
              {...form.register(picture)}
              legend={legend}
              groups={[{ options: sources.filter(({ value }) => !isTwice || value !== "first_highlight") }]}
              error={errors[picture]?.message}
            />
            {isTwice && values[picture] === "first_highlight" && <p className="text-sm">{openingInHighlights}</p>}
            {values[picture] === "photo" && (
              <>
                <p className="text-sm text-muted-foreground">Se o imóvel sair do site, a imagem sai junto.</p>
                <PhotoChoice
                  label={legend}
                  chosen={values[photo]}
                  onChoose={(key) => {
                    form.setValue(photo, key, showing);
                    form.clearErrors(picture);
                  }}
                />
              </>
            )}
          </div>
        );
      })}
    </>
  );
}

function NameStep({ form, error }: { form: Form; error?: string }) {
  return (
    <FormField label="Nome" help="Só você vê este nome." error={error}>
      {(field) => <Input {...field} {...form.register("name")} maxLength={maxName * 2} autoComplete="off" />}
    </FormField>
  );
}

function Saved({ template, onClose }: { template: OwnTemplate; onClose: () => void }) {
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => title.current?.focus(), []);
  return (
    <div className="space-y-4">
      <h3 ref={title} tabIndex={-1} className="text-base font-semibold">
        Modelo salvo.
      </h3>
      <div className="flex flex-wrap items-center gap-3">
        <UseTemplate choice={{ template_id: template.id }} headingRef={title} onDone={onClose} />
        <Button variant="outline" className={target} onClick={onClose}>
          Agora não
        </Button>
      </div>
    </div>
  );
}

export type TemplateStart = {
  look: OwnTemplate["look"];
  accent: OwnTemplate["accent"];
  name: string;
  // Of the one that is changed. Without it, what is saved is a new one.
  editing?: OwnTemplate;
  // One step after the other. Without it, all of them are in a list, each with what it has.
  isGuided: boolean;
};

// `siteClassName` has the font of the names of the sites.
export function TemplateForm({
  start,
  templates,
  siteClassName,
  onClose,
}: {
  start: TemplateStart;
  templates: { ready: Template[]; own: OwnTemplate[] };
  siteClassName: string;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const save = useSaveTemplate();
  const afterSuccess = useAfterSuccess();
  const saidLate = useLateFailure(maybeSaved, { recordId: start.editing?.id });
  const [failure, setFailure] = useState<Error>();
  // Of a try without an answer, which may be what refuses the next one.
  const [isUnsure, setIsUnsure] = useState(false);
  const [saved, setSaved] = useState<OwnTemplate>();
  const [showsPreview, setShowsPreview] = useState(false);
  // The one that was read when it was opened: a newer one, read behind it, is of somebody else.
  const [version, setVersion] = useState(start.editing?.version);
  const formRef = useRef<HTMLFormElement>(null);
  const previewRef = useRef<HTMLButtonElement>(null);
  const [lost, setLost] = useState<keyof typeof lostTexts>();
  const [initial, setInitial] = useState(() => toValues(start.look, start.accent, start.name, keyOf(start.look.from)));
  const form = useForm<TemplateValues>({ resolver: zodResolver(templateSchema), defaultValues: initial });
  const { control, formState } = form;
  const { errors, isDirty, isSubmitting } = formState;
  const values = { ...initial, ...useWatch({ control }) } as TemplateValues;
  const draft = toDraft(values);
  const hasHighlights = !values.hidden.includes("highlights");

  const steps: { title: string; summary?: string; fields: (keyof TemplateValues)[]; content: React.ReactNode }[] = [
    ...(start.isGuided
      ? [{ title: "De onde começar?", fields: ["start" as const], content: <StartStep form={form} templates={templates} accent={start.accent} /> }]
      : []),
    {
      title: "O que aparece?",
      summary: shownParts(values).map((part) => partNames[part]).join(", "),
      fields: ["hidden"],
      content: <PartsStep form={form} values={values} />,
    },
    {
      title: "Em que ordem?",
      summary: ["Abertura", ...shownParts(values).map((part) => partNames[part])].join(", "),
      fields: ["order"],
      content: <OrderStep form={form} values={values} />,
    },
    ...(hasHighlights
      ? [{
          title: "Tamanho dos destaques",
          summary: `${sizeNames[values.size]}, até ${values.up_to}`,
          fields: ["size" as const, "up_to" as const],
          content: <SizeStep form={form} />,
        }]
      : []),
    {
      title: "Cor e imagens",
      summary: accentNames[values.accent],
      fields: ["accent", "opening_picture", "opening_key", "contact_picture", "contact_key"],
      content: <PicturesStep form={form} values={values} errors={errors} />,
    },
    { title: "Nome do modelo", summary: values.name, fields: ["name"], content: <NameStep form={form} error={errors.name?.message} /> },
  ];
  const stepsControl = useFormSteps(form, steps.map(({ fields }) => fields));

  // In the list, what was refused opens first.
  const showProblem = () => {
    if (start.isGuided) return stepsControl.showProblem();
    setTimeout(() => {
      const refused = formRef.current?.querySelector<HTMLElement>("[aria-invalid=true]");
      const field = refused?.matches("input") ? refused : (refused?.querySelector<HTMLElement>("input:checked") ?? refused?.querySelector("input"));
      field?.focus();
    });
  };

  const submit = () => form.handleSubmit(async (sent) => {
    setFailure(undefined);
    const { accent, look } = toDraft(sent);
    const editing = start.editing && version !== undefined ? { id: start.editing.id, version } : undefined;
    try {
      const template = await save({ name: sent.name.trim(), accent, look }, editing);
      saidLate.answered();
      afterSuccess(() => setSaved(template), onClose);
    } catch (error) {
      if (saidLate(error)) return;
      if (showFieldFailure(form, error)) showProblem();
      else if (error instanceof Error) {
        const isMissing = editing && error instanceof ApiError && error.status === 404;
        if (isUnconfirmed(error)) setIsUnsure(true);
        if (!isMissing || (await takeNewer().catch(() => true))) setFailure(error);
      }
    }
  }, showProblem)();

  // False when it was deleted, or cannot be read any more: what is in the form is then saved as a new one.
  async function takeNewer() {
    const { own, unreadable } = await client.fetchQuery({ ...templatesQuery, staleTime: 0 });
    const isIt = ({ id }: { id: string }) => id === start.editing?.id;
    const newer = own.find(isIt);
    if (newer) {
      const theirs = toValues(newer.look, newer.accent, newer.name, keyOf(newer.look.from));
      const kept = withChanges(theirs, initial, form.getValues());
      form.reset(theirs);
      form.reset(kept, { keepDefaultValues: true });
      setInitial(theirs);
    }
    setVersion(newer?.version);
    setLost(newer ? undefined : unreadable.some(isIt) ? "unreadable" : "deleted");
    return Boolean(newer);
  }

  async function reload() {
    const isThere = await takeNewer();
    setFailure(undefined);
    setIsUnsure(false);
    // The line that says what became of it takes the focus by itself.
    if (isThere) previewRef.current?.focus();
  }

  if (saved) return <Saved template={saved} onClose={onClose} />;
  return (
    <>
      <form
        ref={formRef}
        noValidate
        className="grid grid-cols-[minmax(0,1fr)] gap-6 lg:grid-cols-[9rem_minmax(0,1fr)]"
        onSubmit={(event) => {
          event.preventDefault();
          if (isSubmitting) return;
          if (start.isGuided) void stepsControl.submit(submit);
          else void submit();
        }}
      >
        {/* Beside the steps when there is room, and always in sight. */}
        <div className="flex flex-wrap items-end gap-4 lg:sticky lg:top-0 lg:self-start">
          <TemplateDrawing look={{ ...start.look, ...draft.look }} accent={draft.accent} className="w-24 lg:w-full" />
          <Button ref={previewRef} variant="outline" className={target} onClick={() => setShowsPreview(true)}>
            <Eye aria-hidden />
            Ver prévia
          </Button>
        </div>
        <div className="min-w-0 space-y-6">
          {failure && (
            <SaveFailure
              error={failure}
              staleText={isUnsure ? maybeSaved : undefined}
              unconfirmed={maybeSaved}
              keepsTyped="O que você mudou continua aqui."
              onReload={start.editing && reload}
            />
          )}
          {lost && (
            <p ref={focusOnMount} tabIndex={-1} className="text-sm">
              {lostTexts[lost]}
            </p>
          )}
          {start.isGuided ? (
            <FormSteps
              control={stepsControl}
              steps={steps}
              dirty={isDirty}
              pending={isSubmitting}
              saveLabel="Salvar modelo"
              onSave={() => void submit()}
            />
          ) : (
            <>
              {steps.map(({ title, summary, fields, content }) => (
                <ClosedSection key={title} title={title} summary={summary} isHeld={fields.some((field) => errors[field])}>
                  <div className="space-y-6">{content}</div>
                </ClosedSection>
              ))}
              <FormSheetFooter dirty={isDirty} pending={isSubmitting}>
                Salvar modelo
              </FormSheetFooter>
            </>
          )}
        </div>
      </form>
      {/* Outside of the form: the pages of the site have their own. */}
      {showsPreview && (
        <DraftPreview
          draft={draft}
          className={siteClassName}
          onClose={() => {
            flushSync(() => setShowsPreview(false));
            previewRef.current?.focus();
          }}
        />
      )}
    </>
  );
}
