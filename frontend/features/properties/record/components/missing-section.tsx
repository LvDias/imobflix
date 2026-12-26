"use client";

import { ChevronDown, ListTodo } from "lucide-react";
import { useId, useState } from "react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { counted } from "../../shared/format";

export type MissingItem = { name: string; label: string; solve: (opener: HTMLElement) => void };

export function MissingSection({
  id,
  title,
  missing,
  what = "o imóvel",
}: {
  id: string;
  title: string;
  missing: MissingItem[];
  what?: string;
}) {
  const listId = useId();
  const [expanded, setExpanded] = useState(false);
  return (
    <section aria-labelledby={id}>
      <Card className="flex-row flex-wrap items-center justify-between gap-3 p-4">
        <h2 id={id} tabIndex={-1} className="text-base font-semibold">
          {title}
        </h2>
        <Button
          variant="outline"
          className="h-11 w-fit md:h-9"
          aria-expanded={expanded}
          aria-controls={listId}
          onClick={() => setExpanded(!expanded)}
        >
          <ListTodo aria-hidden />
          {missing.length === 1 ? "Falta" : "Faltam"} {counted(missing.length, "dado", "dados")}
          <ChevronDown className={expanded ? "rotate-180" : undefined} aria-hidden />
        </Button>
        <div id={listId} hidden={!expanded} className="w-full space-y-2 text-sm">
          <ul className="flex flex-wrap gap-x-4">
            {missing.map(({ label, name, solve }) => (
              <li key={name}>
                <button
                  type="button"
                  className="inline-flex min-h-11 items-center text-left text-primary underline md:min-h-6"
                  onClick={(event) => solve(event.currentTarget)}
                >
                  {label}
                </button>
              </li>
            ))}
          </ul>
          <p className="text-muted-foreground">{`Nada disso impede usar ${what}.`}</p>
        </div>
      </Card>
    </section>
  );
}
