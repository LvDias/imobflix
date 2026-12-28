import { http, HttpResponse } from "msw";
import { businessDate } from "@/components/shared/business-date";
import { isLate } from "@/features/customers/shared/components/dates";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";

type Schemas = components["schemas"];

export const ana = "0193e0a0-0000-7000-8000-00000000000a";
export const caio = "0193e0a0-0000-7000-8000-00000000000c";

export const followUp = (id: string, days: number, more: Partial<Schemas["FollowUpDto"]> = {}): Schemas["FollowUpDto"] => ({
  id,
  action: `Ação ${id}`,
  due_on: businessDate(days),
  due_time: null,
  contact: { id: "bia", name: "Bia Inventada" },
  deal: null,
  assignee: { id: ana, name: "Ana Exemplo" },
  ...more,
});

export const birthday = (id: string, days: number, more: Partial<Schemas["BirthdayDto"]> = {}): Schemas["BirthdayDto"] => ({
  id,
  name: `Cliente ${id}`,
  whatsapp: "+5562999990000",
  birth_date: "1984-05-10",
  birthday_on: businessDate(days),
  turns: 42,
  ...more,
});

export const stoppedDeal = (id: string, days: number): Schemas["DealCardDto"] => ({
  id,
  assignees: [],
  checklist: { done: 0, total: 0 },
  customer: { contact_id: `contato-${id}`, name: `Cliente ${id}` },
  is_late: false,
  labels: [],
  has_removed_floor_plan: false,
  possible_duplicate: false,
  property_title: `Casa ${id}`,
  stage_id: "visita",
  stopped_days: days,
  updated_at: "2026-12-01T12:00:00Z",
  version: 1,
});

export const newLead = (id: string, waited: number): Schemas["DealCardDto"] => ({
  ...stoppedDeal(id, 0),
  stopped_days: null,
  waiting_name: `Cliente ${id}`,
  waiting_since: new Date(Date.now() - waited).toISOString(),
});

function isWhen(row: Schemas["FollowUpDto"], when: string | null) {
  if (!when) return true;
  if (when === "next") return row.due_on > businessDate();
  return row.due_on <= businessDate() && (when === "until_today" || isLate(row) === (when === "late"));
}

export function pageOf<Row>(request: Request, rows: Row[]) {
  const query = new URL(request.url).searchParams;
  const page = Number(query.get("page") ?? 1);
  const per_page = Number(query.get("per_page") ?? 20);
  return HttpResponse.json({
    data: rows.slice((page - 1) * per_page, page * per_page),
    meta: { page, per_page, total: rows.length },
  });
}

export function serveFollowUps(rows: () => Schemas["FollowUpDto"][]) {
  const asked: URLSearchParams[] = [];
  server.use(
    http.get("*/api/follow-ups", ({ request }) => {
      const query = new URL(request.url).searchParams;
      asked.push(query);
      const [when, assignee] = [query.get("when"), query.get("assignee")];
      const [from, to] = [query.get("from"), query.get("to")];
      return pageOf(
        request,
        rows()
          .filter((row) => isWhen(row, when))
          .filter(({ due_on, is_completed }) => (from && to ? due_on >= from && due_on <= to : !is_completed))
          .filter((row) => {
            if (!assignee) return true;
            if (assignee === "nobody") return !row.assignee;
            return row.assignee?.id === (assignee === "me" ? ana : assignee);
          }),
      );
    }),
  );
  return asked;
}
