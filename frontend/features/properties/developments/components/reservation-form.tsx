"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef } from "react";
import { Controller, useForm } from "react-hook-form";
import { businessDate } from "@/components/shared/business-date";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { DateField } from "@/components/shared/date-field";
import { toInstant } from "@/components/shared/dates";
import { RecordBlock } from "@/components/shared/record-block";
import { useActionId } from "@/components/shared/use-action-id";
import { RecordForm, type RecordFormProps } from "../../record/components/record-form";
import { useDevelopment } from "../api/use-developments";
import { useUnitWrites, type Unit } from "../api/use-units";
import { reservationSchema, type ReservationValues } from "../schemas/unit";
import { dayAndTime } from "../unit-texts";
import { unitGone } from "./unit-form";

// `id` is the one of the unit.
export type ReservationRecord = { id: string; unit: Unit };
type Props = RecordFormProps<ReservationRecord>;

export function RenewForm({ record: { id, unit }, ...props }: Props) {
  const { refresh, renew } = useUnitWrites(unit.development_id);
  return (
    <TermForm
      {...props}
      recordId={id}
      done="Reserva renovada."
      notice={unit.reservation && `Hoje vale até ${dayAndTime(unit.reservation.ends_at)}.`}
      refresh={refresh}
      save={({ ends_at }) => renew(unit, ends_at)}
    />
  );
}

export function ReserveForm({ record: { id, unit }, dealId, ...props }: Props & { dealId: string }) {
  const actionIdOf = useActionId();
  const { refresh, reserve } = useUnitWrites(unit.development_id);
  const development = useDevelopment(unit.development_id);
  const areaRef = useRef<HTMLDivElement>(null);
  return (
    <div ref={areaRef} tabIndex={-1} className="space-y-6">
      <p className="text-sm">Isto não reserva na construtora. Registre aqui depois que ela confirmar.</p>
      <RecordBlock query={development} headingRef={areaRef} what="o empreendimento">
        {({ registration_number }) => (
          <TermForm
            {...props}
            recordId={id}
            done="Reserva registrada."
            asksRegistration={!registration_number}
            refresh={refresh}
            save={(body) => reserve(unit, { ...body, deal_id: dealId, action_id: actionIdOf(body) })}
          />
        )}
      </RecordBlock>
    </div>
  );
}

function TermForm({
  notice,
  asksRegistration = false,
  refresh,
  save,
  done,
  ...props
}: Omit<Props, "record"> & {
  notice?: string | null;
  asksRegistration?: boolean;
  refresh: () => Promise<unknown>;
  save: (body: { ends_at: string; accepts_missing_registration: boolean }) => Promise<Unit>;
  done: string;
}) {
  const form = useForm<ReservationValues>({
    resolver: zodResolver(reservationSchema(asksRegistration)),
    defaultValues: { date: "", time: "", accepts: false },
  });
  const { control, formState, register } = form;
  const { errors } = formState;
  return (
    <RecordForm
      {...props}
      form={form}
      goneText={unitGone}
      done={done}
      fieldNames={{ ends_at: "date", accepts_missing_registration: "accepts" }}
      onGone={() => void refresh()}
      save={({ accepts, date, time }) => save({ ends_at: toInstant(date, time), accepts_missing_registration: accepts })}
    >
      {notice && <p className="text-sm tabular-nums">{notice}</p>}
      <Controller
        control={control}
        name="date"
        render={({ field }) => (
          <DateField
            {...field}
            label="Reservada até"
            min={businessDate()}
            error={errors.date?.message}
            time={{ label: "Hora", ...register("time") }}
          />
        )}
      />
      {asksRegistration && (
        <Controller
          control={control}
          name="accepts"
          render={({ field: { onChange, value, ...field } }) => (
            <CheckboxRow
              {...field}
              label="O registro de incorporação não foi informado. Já conferi com a construtora que a unidade pode ser reservada."
              checked={value}
              onCheckedChange={(checked) => onChange(checked === true)}
              error={errors.accepts?.message}
            />
          )}
        />
      )}
    </RecordForm>
  );
}
