import { z } from "zod";
import { isState, notAState } from "@/lib/states";
import { tooLong } from "../../shared/text";
import type { Category } from "../../shared/options";
import { formatMonth, type Works } from "../format";
import type { Development, DevelopmentChange, NewDevelopment } from "../api/use-developments";

export type NewDevelopmentValues = {
  name: string;
  developer_name: string;
  category: Category | "";
  state: string;
  city: string;
  district: string;
};

export const emptyDevelopment: NewDevelopmentValues = {
  name: "",
  developer_name: "",
  category: "",
  state: "",
  city: "",
  district: "",
};

export const required = (message: string, max: number) =>
  z.string().superRefine((text, context) => {
    const problem = text.trim() ? tooLong(text, max) : message;
    if (problem) context.addIssue({ code: "custom", message: problem });
  });
export const optional = (max: number) =>
  z.string().superRefine((text, context) => {
    const problem = tooLong(text, max);
    if (problem) context.addIssue({ code: "custom", message: problem });
  });
export const chosen = <Values extends string>(message: string) => z.custom<Values>().refine(Boolean, message);

const names = {
  name: required("Informe o nome.", 200),
  developer_name: required("Informe a construtora.", 120),
  category: chosen<Category | "">("Escolha a categoria."),
};

export const newDevelopmentSchema = z.object({
  ...names,
  state: z.string().superRefine((state, context) => {
    const problem = !state ? "Escolha o estado." : isState(state) ? undefined : notAState;
    if (problem) context.addIssue({ code: "custom", message: problem });
  }),
  city: required("Informe a cidade.", 120),
  district: required("Informe o bairro.", 120),
});

export function toNewDevelopment(values: NewDevelopmentValues, action_id: string): NewDevelopment | undefined {
  const { category, city, developer_name, district, name, state } = values;
  if (!category) return undefined;
  return {
    action_id,
    name: name.trim(),
    developer_name: developer_name.trim(),
    category,
    state,
    city: city.trim(),
    district: district.trim(),
  };
}

export const differentialFields = ["differential_1", "differential_2", "differential_3"] as const;

export type DataValues = Record<(typeof differentialFields)[number], string> & {
  name: string;
  developer_name: string;
  category: Category | "";
  works: Works | "unknown";
  delivery: string;
  registration_number: string;
};

export function toData(development: Development): DataValues {
  const [differential_1 = "", differential_2 = "", differential_3 = ""] = development.differentials;
  return {
    name: development.name,
    developer_name: development.developer.name,
    category: development.category,
    works: development.works ?? "unknown",
    delivery: development.delivery_month ? formatMonth(development.delivery_month) : "",
    registration_number: development.registration_number ?? "",
    differential_1,
    differential_2,
    differential_3,
  };
}

export const dataSchema = z.object({
  ...names,
  works: z.custom<Works | "unknown">(),
  delivery: z
    .string()
    .trim()
    .regex(/^$|^(0?[1-9]|1[0-2])\/\d{4}$/, "Informe o mês e o ano, como 12/2028."),
  registration_number: z.string(),
  differential_1: optional(120),
  differential_2: optional(120),
  differential_3: optional(120),
});

// Without the developer, which goes only when the person changed it.
export function toDataChange(values: DataValues): DevelopmentChange {
  const [month, year] = values.delivery.trim().split("/");
  return {
    name: values.name.trim(),
    ...(values.category && { category: values.category }),
    works: values.works === "unknown" ? null : values.works,
    delivery_month: year ? `${year}-${month.padStart(2, "0")}` : null,
    registration_number: values.registration_number.trim() || null,
    differentials: differentialFields.map((field) => values[field].trim()).filter(Boolean),
  };
}
