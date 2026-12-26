import { ClosedSection } from "@/components/shared/folded-section";

// A closed row of the page, drawn as the cards around it.
export function SecurityRow(props: Omit<React.ComponentProps<typeof ClosedSection>, "className">) {
  return (
    <ClosedSection
      {...props}
      className="rounded-xl border bg-card px-4 pt-2 pb-4 text-card-foreground shadow-sm has-[>[hidden]]:space-y-0 has-[>[hidden]]:pb-2 [&_h2]:text-base"
    />
  );
}
