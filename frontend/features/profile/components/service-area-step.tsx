"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm } from "react-hook-form";
import { TagField } from "@/components/shared/tag-field";
import { allTags, toTags } from "@/components/shared/tags";
import { serviceAreaSchema } from "../schemas/steps";
import { FieldsGroup } from "./fields-group";
import { StepForm, type StepProps } from "./step-form";
import { neededToPublish } from "./steps";

export function ServiceAreaStep(props: StepProps) {
  const { cities, neighborhoods, specialties } = props.profile.public;
  const form = useForm({
    resolver: zodResolver(serviceAreaSchema),
    defaultValues: {
      cities: toTags(cities),
      neighborhoods: toTags(neighborhoods),
      specialties: toTags(specialties),
    },
  });

  return (
    <StepForm
      {...props}
      step="service_area"
      form={form}
      change={(values, version) => ({
        step: "service_area",
        body: {
          version,
          cities: allTags(values.cities),
          neighborhoods: allTags(values.neighborhoods),
          specialties: allTags(values.specialties),
        },
      })}
    >
      <FieldsGroup title="Nos seus anúncios" visibility="public">
        <Controller
          control={form.control}
          name="cities"
          render={({ field, fieldState }) => (
            <TagField {...field} label="Cidades" help={neededToPublish} error={fieldState.error?.message} />
          )}
        />
        <Controller
          control={form.control}
          name="neighborhoods"
          render={({ field, fieldState }) => (
            <TagField {...field} label="Bairros" error={fieldState.error?.message} />
          )}
        />
        <Controller
          control={form.control}
          name="specialties"
          render={({ field, fieldState }) => (
            <TagField
              {...field}
              label="Especialidades"
              help="Exemplos: lançamentos, alto padrão, locação."
              error={fieldState.error?.message}
            />
          )}
        />
      </FieldsGroup>
    </StepForm>
  );
}
