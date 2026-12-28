import { z } from "zod";
import { businessDate, invalidDate, isValidDate } from "@/components/shared/business-date";
import type { DocumentType } from "@/components/shared/document-number";
import { requiredField } from "@/components/shared/messages";
import { invalidMoney, parseMoney } from "@/components/shared/money";
import type { lossReasonLabels } from "@/features/customers/shared/components/history-text";
import { checkFee, feeShape } from "@/features/customers/shared/schemas/fee";
import { addressSchema, documentSchema, rgIssuerSchema, rgSchema } from "@/features/customers/shared/schemas/identity";
import { text } from "@/features/customers/shared/schemas/text";

export const requiredToClose = {
  property_title: "Informe o título do imóvel.",
  value: "Informe o valor de venda.",
  fee: "Informe os honorários ou zero.",
  closed_on: "Informe a data de fechamento.",
};

const closedOn = z
  .string()
  .refine(isValidDate, invalidDate)
  .refine((date) => !isValidDate(date) || date <= businessDate(), "A data não pode ser futura.");

export const rentedSchema = z.object({ ...feeShape, property_title: z.string(), closed_on: closedOn });

export const closingSchema = z
  .object({
    ...feeShape,
    property_title: text(200).refine(Boolean, requiredToClose.property_title),
    value: z.string().superRefine((value, context) => {
      const cents = parseMoney(value);
      if (!value.trim() || cents === 0) context.addIssue({ code: "custom", message: requiredToClose.value });
      else if (cents === undefined) context.addIssue({ code: "custom", message: invalidMoney });
    }),
    closed_on: closedOn,
  })
  .superRefine((values, context) => {
    const typed = `fee_${values.fee_typed}` as const;
    if (!values[typed].trim()) context.addIssue({ code: "custom", path: [typed], message: requiredToClose.fee });
  })
  .superRefine(checkFee);

export type ClosingValues = z.input<typeof closingSchema>;

export const lossSchema = z
  .object({
    reason: z
      .custom<keyof typeof lossReasonLabels | "">()
      .refine((reason) => reason !== "", "Escolha um motivo."),
    text: text(2000),
  })
  .superRefine(({ reason, text }, context) => {
    if (reason === "other" && !text) {
      context.addIssue({ code: "custom", path: ["text"], message: "Conte o que aconteceu." });
    }
  });

export const reopeningSchema = z.object({
  reason: text(2000).refine(Boolean, "Conte por que está reabrindo."),
  stage_id: z.string(),
});

export const buyerSchema = (documentType: DocumentType, required: string[]) =>
  z
    .object({
      ...addressSchema.shape,
      document: documentSchema(documentType),
      rg: rgSchema,
      rg_issuer: rgIssuerSchema,
    })
    .superRefine((values, context) => {
      for (const [name, value] of Object.entries(values)) {
        if (required.includes(name) && !value) {
          context.addIssue({ code: "custom", path: [name], message: requiredField });
        }
      }
    });

export type BuyerValues = z.input<ReturnType<typeof buyerSchema>>;
