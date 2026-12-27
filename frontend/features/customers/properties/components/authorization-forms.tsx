"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import { useState } from "react";
import { Controller, useForm, useWatch, type Control, type FieldPath } from "react-hook-form";
import { z } from "zod";
import { invalidDate, isValidDate } from "@/components/shared/business-date";
import { CheckboxList } from "@/components/shared/checkbox-list";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { DateField } from "@/components/shared/date-field";
import { FieldProblem } from "@/components/shared/field-problem";
import { FormField } from "@/components/shared/form-field";
import { useFormSteps } from "@/components/shared/form-steps";
import { MoneyField } from "@/components/shared/money-field";
import { RadioField } from "@/components/shared/radio-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Input } from "@/components/ui/input";
import { formatDay } from "@/features/customers/shared/components/dates";
import { FileField } from "@/features/customers/shared/components/file-field";
import { useAuthorizationWrites, type Authorization, type Purpose } from "../api/use-authorizations";
import type { PropertyOwner } from "../api/use-property";
import { authorizationSchema, toTerms, toValues, type AuthorizationValues } from "../schemas/authorization";
import { PropertyForm, type PropertyFormProps } from "./property-form";
import { personId } from "./person-name";

export const purposeTexts: Record<Purpose, string> = { sale: "Venda", rent: "Locação", sale_and_rent: "Venda e locação" };
const fileHelp = "PDF, JPG, PNG ou WebP, até 20 MB.";
const sending = (progress: number | undefined) =>
  progress === undefined ? undefined : `Enviando… ${Math.floor(progress * 100)}%`;

function Choice({
  control,
  name,
  legend,
  options,
}: {
  control: Control<AuthorizationValues>;
  name: FieldPath<AuthorizationValues> & ("purpose" | "is_exclusive" | "term" | "fee_kind");
  legend: string;
  options: { value: string; label: string }[];
}) {
  return (
    <Controller
      control={control}
      name={name}
      render={({ field: { onChange, ...field }, fieldState }) => (
        <RadioField
          {...field}
          legend={legend}
          options={options}
          error={fieldState.error?.message}
          onValueChange={onChange}
          className="gap-0"
        />
      )}
    />
  );
}

function Day({
  control,
  name,
  label,
}: {
  control: Control<AuthorizationValues>;
  name: "starts_on" | "ends_on" | "exclusive_until";
  label: string;
}) {
  return (
    <Controller
      control={control}
      name={name}
      render={({ field, fieldState }) => <DateField {...field} label={label} error={fieldState.error?.message} />}
    />
  );
}

// In the order of the screen, for the focus to go to the first refused one.
const fieldsOfSteps = [
  ["signer_ids", "given_to"],
  ["purpose", "starts_on", "term", "ends_on", "is_exclusive", "exclusive_until"],
  ["fee_kind", "fee", "file"],
] as const;

export type AuthorizationStart = { owners: PropertyOwner[]; authorization?: Authorization; takesPlace: boolean };

export function AuthorizationForm({
  start: { owners, authorization, takesPlace },
  propertyId,
  purpose,
  ...props
}: PropertyFormProps<AuthorizationStart> & { propertyId: string; purpose: Purpose }) {
  const writes = useAuthorizationWrites(propertyId);
  const [progress, setProgress] = useState<number>();
  const [actionIds] = useState(() => new Map<string, string>());
  // Who already gave it may stay after leaving the property.
  const present = owners.filter(({ is_removed }) => !is_removed);
  const former = (authorization?.signers ?? []).filter((signer) =>
    present.every((owner) => personId(owner) !== personId(signer)),
  );
  const people = [
    ...present.map((owner) => ({ id: personId(owner), label: owner.name })),
    ...former.map((signer) => ({
      id: personId(signer),
      label: `${signer.name} (${owners.some((owner) => personId(owner) === personId(signer)) ? "cliente removido" : "não é mais proprietário"})`,
    })),
  ];
  const allowed: Purpose[] = purpose === "sale_and_rent" ? ["sale", "rent", "sale_and_rent"] : [purpose];
  if (authorization && !allowed.includes(authorization.purpose)) allowed.push(authorization.purpose);

  const form = useForm({
    resolver: zodResolver(authorizationSchema(authorization?.ended_on)),
    defaultValues: toValues(authorization, {
      signer: people.length === 1 ? people[0].id : undefined,
      purpose: allowed.length === 1 ? allowed[0] : undefined,
    }),
  });
  const steps = useFormSteps(form, fieldsOfSteps);
  const { control, formState, register } = form;
  const [is_exclusive, term, fee_kind, signer_ids] = useWatch({
    control,
    name: ["is_exclusive", "term", "fee_kind", "signer_ids"],
  });
  const leavesInFile =
    authorization?.file && authorization.signers.some((signer) => !signer_ids.includes(personId(signer)));

  // The same content sent again, after a lost answer, is the same authorization.
  function actionIdOf(values: AuthorizationValues) {
    const { file, ...rest } = values;
    const key = JSON.stringify([rest, file?.name, file?.size, file?.lastModified]);
    const id = actionIds.get(key) ?? crypto.randomUUID();
    actionIds.set(key, id);
    return id;
  }

  const given = (
    <>
      {takesPlace && (
        <p className="text-sm text-muted-foreground">
          A partir do início, ela toma o lugar da atual da mesma finalidade. A anterior fica guardada.
        </p>
      )}
      <Controller
        control={control}
        name="signer_ids"
        render={({ field, fieldState }) => (
          <fieldset ref={field.ref} tabIndex={-1} className="space-y-2">
            <legend className="text-sm font-medium">Quem autorizou</legend>
            <CheckboxList options={people} value={field.value} onChange={field.onChange} />
            {fieldState.error && <FieldProblem>{fieldState.error.message}</FieldProblem>}
          </fieldset>
        )}
      />
      {leavesInFile && (
        <Alert role="note">
          <Info aria-hidden />
          <AlertDescription className="text-foreground">
            O arquivo assinado continua guardado. Se ele tiver dados de quem você tirou, troque o arquivo depois de salvar.
          </AlertDescription>
        </Alert>
      )}
      <FormField
        label="A quem foi dada"
        help="A pessoa ou a empresa que está no documento."
        error={formState.errors.given_to?.message}
      >
        {(field) => <Input {...field} {...register("given_to")} autoComplete="off" />}
      </FormField>
    </>
  );
  const period = (
    <>
      <Choice
        control={control}
        name="purpose"
        legend="Finalidade"
        options={allowed.map((value) => ({ value, label: purposeTexts[value] }))}
      />
      <Day control={control} name="starts_on" label="Início" />
      <Choice
        control={control}
        name="term"
        legend="Prazo"
        options={[
          { value: "date", label: "Tem data para acabar" },
          { value: "no_end", label: "Prazo indeterminado" },
        ]}
      />
      {term === "date" && <Day control={control} name="ends_on" label="Fim" />}
      <Choice
        control={control}
        name="is_exclusive"
        legend="Exclusiva"
        options={[
          { value: "yes", label: "Sim" },
          { value: "no", label: "Não" },
        ]}
      />
      {is_exclusive === "yes" && <Day control={control} name="exclusive_until" label="Exclusividade até (opcional)" />}
    </>
  );
  const agreed = (
    <>
      <Choice
        control={control}
        name="fee_kind"
        legend="Honorários combinados"
        options={[
          { value: "none", label: "Não informar" },
          { value: "percentage", label: "Em porcentagem" },
          { value: "amount", label: "Em reais" },
        ]}
      />
      {fee_kind !== "none" && (
        <FormField
          label={fee_kind === "amount" ? "Honorários em reais" : "Honorários em %"}
          error={formState.errors.fee?.message}
        >
          {(field) =>
            fee_kind === "amount" ? (
              <MoneyField {...field} {...register("fee")} />
            ) : (
              <Input {...field} {...register("fee")} inputMode="decimal" autoComplete="off" className="tabular-nums" />
            )
          }
        </FormField>
      )}
      {!authorization && (
        <Controller
          control={control}
          name="file"
          render={({ field, fieldState }) => (
            <FileField
              ref={field.ref}
              label="Arquivo assinado (opcional)"
              help={`Você pode enviar depois. ${fileHelp}`}
              error={fieldState.error?.message}
              file={field.value}
              onChange={field.onChange}
              disabled={formState.isSubmitting}
            />
          )}
        />
      )}
    </>
  );

  return (
    <PropertyForm
      {...props}
      form={form}
      fieldNames={{ file_name: "file" }}
      steps={
        authorization
          ? undefined
          : {
              control: steps,
              items: [
                { title: "Quem autorizou e a quem", content: given },
                { title: "Finalidade e prazo", later: "Os honorários e o arquivo assinado podem ficar para depois.", content: period },
                { title: "Honorários e arquivo assinado", content: agreed },
              ],
            }
      }
      recordId={authorization?.id}
      notice={authorization ? "Autorização corrigida." : "Autorização registrada."}
      pendingLabel={sending(progress)}
      unconfirmed={() =>
        authorization
          ? undefined
          : "Não deu para confirmar se a autorização foi registrada. Confira na lista antes de registrar de novo."
      }
      before={async () => true}
      save={async (values) => {
        if (authorization) return writes.correct(authorization, toTerms(values));
        try {
          await writes.register(actionIdOf(values), toTerms(values), values.file, values.file ? setProgress : () => {});
        } finally {
          setProgress(undefined);
        }
      }}
    >
      {authorization && (
        <>
          {given}
          {period}
          {agreed}
        </>
      )}
    </PropertyForm>
  );
}

export function EndingForm({
  start: authorization,
  propertyId,
  ...props
}: PropertyFormProps<Authorization> & { propertyId: string }) {
  const { end } = useAuthorizationWrites(propertyId);
  const { starts_on, ends_on, ended_on } = authorization;
  const form = useForm({
    resolver: zodResolver(
      z.object({
        last_day: z
          .string()
          .refine(isValidDate, invalidDate)
          .refine(
            (day) => !isValidDate(day) || (day >= starts_on && (!ends_on || day <= ends_on)),
            "O último dia fica entre o início e o fim da autorização.",
          ),
      }),
    ),
    defaultValues: { last_day: ended_on ?? "" },
  });
  return (
    <PropertyForm
      {...props}
      form={form}
      recordId={authorization.id}
      notice="Último dia da autorização salvo."
      before={async () => true}
      save={({ last_day }) => end(authorization, last_day)}
    >
      <p className="text-sm text-muted-foreground">
        A autorização vale até o último dia, inclusive. O arquivo assinado continua guardado.
      </p>
      <Controller
        control={form.control}
        name="last_day"
        render={({ field, fieldState }) => (
          <DateField
            {...field}
            label="Último dia"
            help={ends_on ? `De ${formatDay(starts_on)} a ${formatDay(ends_on)}.` : `A partir de ${formatDay(starts_on)}.`}
            error={fieldState.error?.message}
          />
        )}
      />
    </PropertyForm>
  );
}

export function SignedFileForm({
  start: authorization,
  propertyId,
  ...props
}: PropertyFormProps<Authorization> & { propertyId: string }) {
  const { sendFile } = useAuthorizationWrites(propertyId);
  const [progress, setProgress] = useState<number>();
  const current = authorization.file;
  const form = useForm({
    resolver: zodResolver(
      z.object({
        file: z.custom<File | null>(Boolean, "Escolha o arquivo assinado."),
        replaces_file: z.boolean().refine((confirmed) => confirmed || !current, "Confirme para trocar o arquivo."),
      }),
    ),
    defaultValues: { file: null, replaces_file: false },
  });
  const { control, formState } = form;
  return (
    <PropertyForm
      {...props}
      form={form}
      fieldNames={{ file_name: "file" }}
      recordId={authorization.id}
      notice={current ? "Arquivo assinado trocado." : "Arquivo assinado enviado."}
      submitLabel={current ? "Trocar arquivo assinado" : "Enviar"}
      pendingLabel={sending(progress)}
      before={async () => true}
      save={async ({ file, replaces_file }) => {
        if (!file) return false;
        try {
          await sendFile(authorization, { file, replaces_file }, setProgress);
        } finally {
          setProgress(undefined);
        }
      }}
    >
      {current && <p className="text-sm wrap-anywhere">Arquivo atual: {current.file_name}</p>}
      <Controller
        control={control}
        name="file"
        render={({ field, fieldState }) => (
          <FileField
            ref={field.ref}
            label={current ? "Novo arquivo" : "Arquivo assinado"}
            help={fileHelp}
            error={fieldState.error?.message}
            file={field.value}
            onChange={field.onChange}
            disabled={formState.isSubmitting}
          />
        )}
      />
      {current && (
        <Controller
          control={control}
          name="replaces_file"
          render={({ field: { value, onChange, ...field }, fieldState }) => (
            <CheckboxRow
              {...field}
              checked={value}
              onCheckedChange={(checked) => onChange(checked === true)}
              label="Apagar o arquivo atual e guardar o novo no lugar"
              hint="O arquivo atual é apagado de vez."
              error={fieldState.error?.message}
            />
          )}
        />
      )}
    </PropertyForm>
  );
}
