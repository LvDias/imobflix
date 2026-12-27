import { describe, expect, it } from "vitest";
import { templates } from "@/e2e/site-templates-looks";
import { copyName, maxName, move, shownParts, templateSchema, toDraft, toValues, withChanges } from "./draft";

const values = toValues(templates[0].look, "green", "Meu");

describe("the draft of a template", () => {
  it.each(templates)("begins as $name is, and sends the same", ({ look }) => {
    const { opening, home, contact_page } = look;
    expect(toDraft(toValues(look, "red"))).toEqual({ accent: "red", look: { opening, home, contact_page } });
  });

  it("turns a part on again before the contact when the template did not have it", () => {
    const only = toValues({ ...templates[0].look, home: [{ block: "contact" }] }, "green");
    expect(shownParts(only)).toEqual(["contact"]);
    expect(shownParts({ ...only, hidden: [] }).at(-1)).toBe("contact");
  });

  it("moves among the parts that appear, and never out of them", () => {
    const some = { order: ["search", "highlights", "about", "contact"] as (typeof values)["order"], hidden: ["highlights"] as (typeof values)["hidden"] };
    expect(shownParts({ ...some, order: move(some, "about", -1) })).toEqual(["about", "search", "contact"]);
    expect(move(some, "search", -1)).toEqual(some.order);
    expect(move(some, "contact", 1)).toEqual(some.order);
  });

  it("does not send a photo that was not chosen, and does not save without it", () => {
    const waiting = { ...values, opening_picture: "photo" as const };
    expect(toDraft(waiting).look.opening.picture).toBeNull();
    expect(templateSchema.safeParse(waiting).success).toBe(false);
    const chosen = { ...waiting, opening_key: "0193e0a0-0000-7000-8000-0000000000f1" };
    expect(templateSchema.safeParse(chosen).success).toBe(true);
    expect(toDraft(chosen).look.opening.picture).toEqual({ source: "photo", key: chosen.opening_key });
  });

  it("puts only what was changed here over a newer one", () => {
    const before = { ...values, opening_picture: "photo" as const, opening_key: "a", hidden: ["about", "areas"] as (typeof values)["hidden"] };
    const theirs = { ...before, name: "Deles", accent: "pink" as const, up_to: "3" as const, opening_picture: "portrait" as const, opening_key: "" };
    expect(withChanges(theirs, before, { ...before, hidden: before.hidden.toReversed() })).toEqual(theirs);
    expect(withChanges(theirs, before, { ...before, name: "Nosso" })).toEqual({ ...theirs, name: "Nosso" });
    // Another photo is of the source that was chosen with it.
    const mine = { ...before, opening_key: "b", hidden: [] };
    expect(withChanges(theirs, before, mine)).toEqual({ ...theirs, opening_picture: "photo", opening_key: "b", hidden: [] });
  });

  it("decides each part that is off by itself", () => {
    const hiding = (...hidden: (typeof values)["hidden"]) => ({ ...values, hidden });
    const merged = (theirs: typeof values, before: typeof values, mine: typeof values) => withChanges(theirs, before, mine).hidden;
    // Another one was turned off on each side.
    expect(merged(hiding("areas", "about"), hiding("areas"), hiding("areas", "search"))).toEqual(["search", "about", "areas"]);
    // Turned on here, and another one there.
    expect(merged(hiding("areas"), hiding("areas", "about"), hiding("about"))).toEqual([]);
  });

  it("counts the name as the API does, and cuts the one of a copy", () => {
    const named = (name: string) => templateSchema.safeParse({ ...values, name }).success;
    expect([named("  "), named("🏡".repeat(maxName)), named("a".repeat(maxName + 1))]).toEqual([false, true, false]);
    expect([...copyName("🏡".repeat(maxName))]).toHaveLength(maxName);
  });
});
