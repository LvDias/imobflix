import { z } from "zod";
import { checkDetails, emptyDetails, reportTo, toDetails, toDetailsBody, type Details } from "../../shared/details";
import type { Category } from "../../shared/options";
import type { FloorPlan, FloorPlanTerms } from "../api/use-developments";
import { required } from "./development";

export type Availability = FloorPlan["availability"];
export type FloorPlanValues = Details & { name: string; category: Category; availability: Availability };

// Without the ones of a unit: floor, year and furniture.
export const planDetails = [
  "private_area",
  "total_area",
  "bedrooms",
  "suites",
  "bathrooms",
  "private_bathroom",
  "rooms",
  "floors",
  "parking_spaces",
] as const;

export const toFloorPlan = (plan: FloorPlan | undefined, category: Category): FloorPlanValues => ({
  name: plan?.name ?? "",
  category: plan?.category ?? category,
  availability: plan?.availability ?? "available",
  ...(plan ? toDetails(plan) : emptyDetails),
});

export const floorPlanSchema = z
  .custom<FloorPlanValues>()
  .superRefine((values, context) => checkDetails(values, values.category, reportTo(context)))
  .superRefine(({ name }, context) => {
    const problem = required("Informe o nome da planta.", 120).safeParse(name).error?.issues[0]?.message;
    if (problem) context.addIssue({ code: "custom", path: ["name"], message: problem });
  });

export function toFloorPlanTerms(values: FloorPlanValues): FloorPlanTerms {
  const { availability, category, name } = values;
  const details = toDetailsBody(values, category);
  return {
    name: name.trim(),
    category,
    availability,
    ...Object.fromEntries(planDetails.filter((field) => field in details).map((field) => [field, details[field]])),
  };
}
