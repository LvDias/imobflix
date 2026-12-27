import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answer } from "./answer";

export const contactKey = (id: string) => ["customers", "contact", id];

export const readContact = (id: string, signal?: AbortSignal) =>
  answer(api.GET("/api/contacts/{id}", { params: { path: { id } }, signal }));

export function revealField(id: string, field: components["schemas"]["RevealableFieldDto"]) {
  return async () => {
    const { value } = await answer(
      api.POST("/api/contacts/{id}/reveals", { params: { path: { id } }, body: { field } }),
    );
    return value;
  };
}
