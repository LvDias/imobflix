"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useRef, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { CopyButton } from "@/components/shared/copy-button";
import { EditButton } from "@/components/shared/edit-button";
import { FormField } from "@/components/shared/form-field";
import { RecordBlock } from "@/components/shared/record-block";
import { nothingYet, RowNote } from "@/components/shared/record-rows";
import { RecordSection } from "@/components/shared/record-section";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { useCanEditProperty, usePropertyWrites, type Property } from "../../shared/api/use-properties";
import { counted } from "../../shared/format";
import { tooLong } from "../../shared/text";
import { textToSend } from "../../shared/text-to-send";
import { useAdTexts, useAdTextWrites, type AdChannel, type AdText, type AdTexts } from "../api/use-ad-texts";
import { LongText } from "./long-text";
import { RecordForm, RecordSheet, type RecordFormProps } from "./record-form";
import { useEditors, type Editor } from "./use-editors";

type Channel = { channel: AdChannel; name: string; copy: string; max: number };

// The limits are the ones of the API, with their sources in docs/product/ad-texts.md.
const channels: Channel[] = [
  { channel: "portal", name: "Portal", copy: "Copiar texto do portal", max: 3_000 },
  { channel: "instagram", name: "Instagram", copy: "Copiar texto do Instagram", max: 2_200 },
  { channel: "whatsapp", name: "WhatsApp", copy: "Copiar texto do WhatsApp", max: 4_096 },
];

const ofChannel = ({ texts }: AdTexts, wanted: AdChannel) => texts.find(({ channel }) => channel === wanted);

type Shared = {
  property: Property;
  // Who writes, with the CRECI. Undefined while it is read, and until then nobody writes.
  signature: string | undefined;
};

export function AdTextsSection({ property, signature, ...section }: Shared & { id: string; title: string }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useAdTexts(property.id);
  const editorOf = useEditors(query.data !== undefined);
  const count = query.data?.texts.length;
  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      summary={count === undefined ? undefined : count === 0 ? nothingYet : counted(count, "texto", "textos")}
    >
      <RecordBlock query={query} headingRef={headingRef} what="os textos do anúncio">
        {(data) => (
          <div className="space-y-6">
            <RowNote text={data.texts.some((text) => text.has_changed_property) && "O imóvel mudou"} />
            {channels.map((channel) => {
              const id = `${section.id}-${channel.channel}`;
              return (
                <ChannelText
                  key={id}
                  {...{ id, channel, data, property, signature }}
                  editor={editorOf(id)}
                />
              );
            })}
          </div>
        )}
      </RecordBlock>
    </RecordSection>
  );
}

function ChannelText({
  id,
  channel,
  data,
  property,
  signature,
  editor,
}: Shared & { id: string; channel: Channel; data: AdTexts; editor: Editor }) {
  const canEdit = useCanEditProperty(property) && signature !== undefined;
  const { reload } = useAdTextWrites(property.id);
  const saved = ofChannel(data, channel.channel);
  const recordOf = (texts: AdTexts) => ({
    id: `${property.id}-${channel.channel}`,
    source_hash: texts.source_hash,
    saved: ofChannel(texts, channel.channel),
  });
  return (
    <div className="space-y-3">
      <h3 id={id} tabIndex={-1} className="scroll-mt-24 text-sm font-semibold">
        {channel.name}
      </h3>
      {saved ? (
        <>
          <LongText>{saved.text}</LongText>
          <Warnings of={saved} />
        </>
      ) : (
        <p className="text-sm text-muted-foreground">Nenhum texto ainda.</p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        {/* Another version was not copied yet. */}
        {saved && (
          <CopyButton key={saved.version} text={saved.text}>
            {channel.copy}
          </CopyButton>
        )}
        {canEdit && (
          <EditButton
            label={saved ? "Editar" : "Criar texto"}
            of={saved ? `texto: ${channel.name}` : `para ${channel.name}`}
            onClick={(event) => editor.show(event.currentTarget)}
          />
        )}
      </div>
      {canEdit && (
        <RecordSheet
          title={`Texto do anúncio: ${channel.name}`}
          record={recordOf(data)}
          reload={async () => {
            const texts = await reload();
            return texts && recordOf(texts);
          }}
          editor={editor}
          roomy
        >
          {(props) => <AdTextForm {...props} channel={channel} property={property} start={textToSend(property, signature)} />}
        </RecordSheet>
      )}
    </div>
  );
}

function Warnings({ of: { has_changed_property, warnings } }: { of: AdText }) {
  const all = [...(has_changed_property ? ["O imóvel mudou depois deste texto. Confira antes de copiar."] : []), ...warnings];
  if (all.length === 0) return null;
  return (
    <ul className="space-y-1 text-sm">
      {all.map((warning) => (
        <li key={warning} className="flex items-start gap-1.5">
          <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden />
          <span className="min-w-0 wrap-anywhere">{warning}</span>
        </li>
      ))}
    </ul>
  );
}

type Base = { id: string; source_hash: string; saved: AdText | undefined };

function AdTextForm({
  record,
  channel: { channel, name, max },
  property,
  start,
  ...props
}: RecordFormProps<Base> & { channel: Channel; property: Property; start: string }) {
  const { reload, save } = useAdTextWrites(property.id);
  const { reload: reloadProperty } = usePropertyWrites();
  // Read again after a conflict, without touching what was typed.
  const [base, setBase] = useState(record);
  const [replaced, setReplaced] = useState<string>();
  const [schema] = useState(() =>
    z.object({
      text: z.string().superRefine((text, context) => {
        const message = text.trim() ? tooLong(text, max) : "Escreva o texto.";
        if (message) context.addIssue({ code: "custom", message });
      }),
    }),
  );
  const form = useForm({ resolver: zodResolver(schema), defaultValues: { text: record.saved?.text ?? start } });
  const text = useWatch({ control: form.control, name: "text" });
  const isReplaced = replaced !== undefined;
  const isSavedByOther = base.saved && base.saved.version !== record.saved?.version && base.saved.text !== text.trim();

  function put(next: string) {
    form.setValue("text", next, { shouldDirty: true, shouldValidate: form.formState.isSubmitted });
  }

  return (
    <RecordForm
      {...props}
      form={form}
      field={undefined}
      keepsTyped
      onReload={async () => {
        const [texts] = await Promise.all([reload(), reloadProperty(property.id)]);
        if (texts) setBase({ ...base, source_hash: texts.source_hash, saved: ofChannel(texts, channel) });
        return texts !== undefined;
      }}
      onGone={() => void reloadProperty(property.id).catch(() => {})}
      save={({ text }) =>
        save(channel, { version: base.saved?.version ?? 0, source_hash: base.source_hash, text: text.trim() })
      }
      done={(_, texts: AdTexts) =>
        ofChannel(texts, channel)?.warnings.length ? "Texto salvo. Confira os avisos antes de copiar." : "Texto salvo."
      }
    >
      <FormField
        label={`Texto para ${name}`}
        help={`${[...text.trim()].length.toLocaleString("pt-BR")} de ${max.toLocaleString("pt-BR")} caracteres`}
        error={tooLong(text, max) ?? form.formState.errors.text?.message}
      >
        {(control) => <Textarea {...control} {...form.register("text")} className="min-h-60" />}
      </FormField>
      {isSavedByOther && (
        <div className="space-y-2">
          <p className="text-sm font-semibold">Texto salvo agora</p>
          <LongText>{base.saved?.text}</LongText>
        </div>
      )}
      {(isReplaced || text !== start) && (
        <Button
          type="button"
          variant="outline"
          className="h-auto min-h-11 w-full whitespace-normal md:min-h-9 md:w-auto"
          onClick={() => {
            put(replaced ?? start);
            setReplaced(isReplaced ? undefined : text);
          }}
        >
          {isReplaced ? "Desfazer" : "Começar de novo com os dados do imóvel"}
        </Button>
      )}
    </RecordForm>
  );
}
