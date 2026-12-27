"use client";

import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { cn } from "cn";
import { isValidInternationalPhone } from "@/components/shared/international-phone";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { brandName } from "@/lib/brand";
import { sendLead, type LeadAnswer } from "../api/send-lead";
import type { Purpose, Site } from "../types";
import { control } from "./filter-fields";
import type { SendTo } from "./property-page";
import { OutsideLink, SiteButtonLink, WhatsappButton, buttonClass, linkClass } from "./site-button";

// As the API reads it: Brazil without a code, and any other country with "+".
export function isWhatsapp(typed: string) {
  const digits = typed.replace(/\D/g, "");
  if (typed.trim().startsWith("+")) return isValidInternationalPhone(`+${digits}`);
  return isValidInternationalPhone(digits.length > 11 && digits.startsWith("55") ? `+${digits}` : `+55${digits}`);
}

const schema = z.object({
  name: z.string().trim().min(1, "Informe o seu nome.").max(120, "Informe o seu nome."),
  whatsapp: z.string().refine(isWhatsapp, "Informe o WhatsApp com DDD, como (62) 99999-0000."),
  email: z.union([z.literal(""), z.email("Confira o e-mail.")], "Confira o e-mail."),
  message: z.string(),
  purpose: z.enum(["sale", "rent"]),
  consent: z.boolean().refine(Boolean, "Marque a autorização para enviar."),
  website: z.string(),
});

type Fields = z.infer<typeof schema>;

const failures: Record<Exclude<LeadAnswer, "received">, string> = {
  invalid: "Confira o nome, o WhatsApp com DDD e o e-mail.",
  busy: "Muitos envios. Tente de novo mais tarde.",
  closed: "Este formulário não está mais recebendo.",
  failed: "Não foi possível enviar agora. Tente de novo mais tarde.",
  unknown: "Não foi possível confirmar o envio. Verifique sua conexão e tente de novo.",
};

const fieldProblems = {
  name: "Informe o seu nome.",
  whatsapp: "Informe o WhatsApp com DDD, como (62) 99999-0000.",
  email: "Confira o e-mail.",
  consent: "Marque a autorização para enviar.",
};

const subscribeNever = () => () => {};

export type AskedListing = { code: string; title: string; isReserved: boolean; purposes: Purpose[] };

type ContactFormProps = {
  name: string;
  form?: NonNullable<Site["form"]>;
  whatsapp?: string;
  // The conversation that is not about the property, for who chose another subject.
  generalWhatsapp?: string;
  list: string;
  sendTo: SendTo;
  listing?: AskedListing;
};

export function ContactForm({ name, form, whatsapp, generalWhatsapp, list, sendTo, listing }: ContactFormProps) {
  const [isSent, setIsSent] = useState(false);
  if (isSent) return <Received name={name} list={list} />;
  if (!form) {
    if (!whatsapp) return null;
    return (
      <>
        <p>Chame {name} no WhatsApp.</p>
        <WhatsappButton href={whatsapp} look="solid" />
      </>
    );
  }
  return (
    <OpenForm
      {...{ name, form, whatsapp, generalWhatsapp, sendTo, listing }}
      onSent={() => setIsSent(true)}
    />
  );
}

function Received({ name, list }: { name: string; list: string }) {
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => title.current?.focus(), []);
  return (
    <div className="grid justify-items-start gap-3">
      <h2 ref={title} tabIndex={-1} className="outline-none">
        Recebemos seus dados.
      </h2>
      <p>{name} entrará em contato em breve.</p>
      <SiteButtonLink href={list} look="outline">
        Ver outros imóveis
      </SiteButtonLink>
    </div>
  );
}

type OpenFormProps = Omit<ContactFormProps, "form" | "list"> & { form: NonNullable<Site["form"]>; onSent: () => void };

function OpenForm({ name, form, whatsapp, generalWhatsapp, sendTo, listing: asked, onSent }: OpenFormProps) {
  const interactive = useSyncExternalStore(subscribeNever, () => true, () => false);
  const [isAbout, setIsAbout] = useState(true);
  const [failure, setFailure] = useState<string>();
  const lastSent = useRef<{ id: string; content: string }>(undefined);
  const isSending = useRef(false);
  const nameField = useRef<HTMLInputElement | null>(null);
  const listing = isAbout ? asked : undefined;
  const hasBoth = listing?.purposes.length === 2;
  const {
    register,
    handleSubmit,
    setError,
    control: formControl,
    formState: { errors, isSubmitting },
  } = useForm<Fields>({
    resolver: zodResolver(schema),
    defaultValues: { name: "", whatsapp: "", email: "", message: "", purpose: "sale", consent: false, website: "" },
  });
  const purpose = useWatch({ control: formControl, name: "purpose" });

  const submit = async (fields: Fields) => {
    setFailure(undefined);
    if (sendTo === "preview") return setFailure("Prévia: nada foi enviado.");
    const lead = {
      name: fields.name,
      whatsapp: fields.whatsapp.trim(),
      email: fields.email || null,
      message: fields.message.trim() || null,
      consent: fields.consent,
      consent_version: form.consent_version,
      website: fields.website,
      // Without the query, which may have what the person searched for.
      page_url: window.location.origin + window.location.pathname,
      property_code: listing?.code ?? null,
      property_purpose: listing ? (hasBoth ? fields.purpose : listing.purposes[0]) : null,
    };
    // The API keeps only the first request of an id: a corrected one needs its own, and the same one must not count twice.
    const content = JSON.stringify(lead);
    if (lastSent.current?.content !== content) lastSent.current = { id: crypto.randomUUID(), content };
    const { answer, field } = await sendLead(sendTo.address, { submission_id: lastSent.current.id, ...lead });
    if (answer === "received") return onSent();
    if (answer === "invalid" && field && Object.hasOwn(fieldProblems, field)) {
      const problem = field as keyof typeof fieldProblems;
      return setError(problem, { message: fieldProblems[problem] }, { shouldFocus: true });
    }
    setFailure(failures[answer]);
  };
  // A second press while it goes does nothing.
  const send = async (event: React.FormEvent) => {
    event.preventDefault();
    if (isSending.current) return;
    isSending.current = true;
    await handleSubmit(submit, () => setFailure(undefined))(event).finally(() => (isSending.current = false));
  };

  const problemOf = (field: keyof typeof fieldProblems) => {
    const text = errors[field]?.message;
    return {
      props: { "aria-invalid": Boolean(text) || undefined, "aria-describedby": text ? `contato-${field}-erro` : undefined },
      text: text && (
        <p id={`contato-${field}-erro`} className="text-sm font-semibold text-destructive">
          {text}
        </p>
      ),
    };
  };
  const problems = {
    name: problemOf("name"),
    whatsapp: problemOf("whatsapp"),
    email: problemOf("email"),
    consent: problemOf("consent"),
  };
  const nameProps = register("name");
  const conversation = listing ? whatsapp : (generalWhatsapp ?? whatsapp);
  const field = "grid min-w-0 gap-1.5";

  return (
    <form method="post" noValidate onSubmit={send} className="grid min-w-0 gap-4">
      {!interactive && (
        <noscript>
          <p>Para enviar por aqui, ligue o JavaScript do navegador.</p>
        </noscript>
      )}
      <fieldset disabled={!interactive} className="grid min-w-0 gap-4">
        {listing && (
          <div className="border-l-3 border-(--site-accent) pl-3">
            <p>
              Sobre: {listing.code} · {listing.title}
            </p>
            <button
              type="button"
              className={cn("min-h-11 text-left", linkClass)}
              onClick={() => {
                setIsAbout(false);
                nameField.current?.focus();
              }}
            >
              Falar de outro assunto
            </button>
          </div>
        )}
        {hasBoth && (
          <fieldset className="min-w-0">
            <legend className="mb-1.5 font-semibold">Quero</legend>
            <div className="flex flex-wrap gap-x-6">
              {(["sale", "rent"] as const).map((option) => (
                <label key={option} className="flex min-h-11 cursor-pointer items-center gap-2">
                  <input
                    type="radio"
                    value={option}
                    checked={purpose === option}
                    {...register("purpose")}
                    className="size-5 accent-(--site-accent)"
                  />
                  {option === "sale" ? "Comprar" : "Alugar"}
                </label>
              ))}
            </div>
          </fieldset>
        )}
        <div className={field}>
          <label htmlFor="contato-name" className="font-semibold">
            Nome
          </label>
          <Input
            id="contato-name"
            autoComplete="name"
            maxLength={120}
            required
            className={control}
            {...nameProps}
            ref={(input) => {
              nameProps.ref(input);
              nameField.current = input;
            }}
            {...problems.name.props}
          />
          {problems.name.text}
        </div>
        <div className={field}>
          <label htmlFor="contato-whatsapp" className="font-semibold">
            WhatsApp com DDD
          </label>
          <Input
            id="contato-whatsapp"
            type="tel"
            autoComplete="tel"
            maxLength={30}
            required
            className={control}
            {...register("whatsapp")}
            {...problems.whatsapp.props}
          />
          {problems.whatsapp.text}
        </div>
        <div className={field}>
          <label htmlFor="contato-email" className="font-semibold">
            E-mail (opcional)
          </label>
          <Input
            id="contato-email"
            type="email"
            autoComplete="email"
            maxLength={254}
            className={control}
            {...register("email", { setValueAs: (value: string) => value.trim() })}
            {...problems.email.props}
          />
          {problems.email.text}
        </div>
        <div className={field}>
          <label htmlFor="contato-message" className="font-semibold">
            Mensagem (opcional)
          </label>
          <Textarea
            id="contato-message"
            rows={3}
            maxLength={2000}
            aria-describedby="contato-message-ajuda"
            className="rounded-none bg-background md:text-base"
            {...register("message")}
          />
          <p id="contato-message-ajuda" className="text-sm text-muted-foreground">
            Não envie documentos nem dados de banco por aqui.
          </p>
        </div>
        <div aria-hidden className="sr-only">
          <label>
            Não preencha
            <input type="text" tabIndex={-1} autoComplete="off" {...register("website")} />
          </label>
        </div>
        {/* The text has an address of e-mail, which is wider than a narrow screen with large text. */}
        <div className={cn(field, "wrap-anywhere")}>
          <label className="flex min-h-11 cursor-pointer items-start gap-3 py-2.5 text-sm">
            <input
              type="checkbox"
              required
              className="size-5.5 shrink-0 accent-(--site-accent)"
              {...register("consent")}
              {...problems.consent.props}
            />
            <span className="min-w-0">{form.consent_text}</span>
          </label>
          {problems.consent.text}
          {form.notice && <p className="text-sm">{form.notice}</p>}
          <ul className="flex flex-wrap gap-x-5 text-sm *:flex *:min-h-11 *:items-center">
            <li>
              <OutsideLink href="/privacidade" className={linkClass}>
                Como o {brandName} trata os dados
              </OutsideLink>
            </li>
            {form.policy_url && (
              <li>
                <OutsideLink href={form.policy_url} className={linkClass}>
                  Política de privacidade de {form.policy_name ?? name}
                </OutsideLink>
              </li>
            )}
          </ul>
        </div>
        <button type="submit" aria-disabled={isSubmitting || undefined} className={buttonClass("solid", "w-full")}>
          {isSubmitting ? "Enviando…" : asked?.isReserved && isAbout ? "Quero saber se voltar" : "Enviar"}
        </button>
      </fieldset>
      {failure && (
        <p role="alert" className="font-semibold text-destructive">
          {failure}
        </p>
      )}
      {conversation && <WhatsappButton href={conversation} className="w-full" />}
    </form>
  );
}
