"use client";

import { Users } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useIsInAgency } from "@/features/customers/shared/api/use-ownership";
import { useCanManagePrivacy } from "@/features/customers/shared/components/identity-fields";
import { useRemovalLanding } from "@/components/shared/focus-next";
import type { MergeSheetType, Person } from "@/features/customers/shared/components/privacy-slots";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import type { DealParty } from "../api/use-deal";
import { useDismissDuplicate, useDuplicates } from "../api/use-duplicates";
import { useFailureReport } from "./failure-report";

export function DuplicateNotice({
  dealId,
  customer,
  MergeSheet,
}: {
  dealId: string;
  customer: DealParty;
  MergeSheet?: MergeSheetType;
}) {
  const textRef = useRef<HTMLParagraphElement>(null);
  const landingRef = useRemovalLanding();
  const query = useDuplicates(customer);
  const dismiss = useDismissDuplicate(dealId);
  const report = useFailureReport(dealId);
  const canManagePrivacy = useCanManagePrivacy();
  const inAgency = useIsInAgency();
  const merging = useSheet(textRef);
  const [other, setOther] = useState<Person>();
  const [dismissing, setDismissing] = useState(false);

  async function confirmDismissal() {
    setDismissing(true);
    landingRef.current = document.querySelector("h1");
    try {
      await dismiss();
      toast.success("Aviso removido.");
    } catch (error) {
      await report(error);
    }
    setDismissing(false);
  }

  return (
    <Alert role="note">
      <Users aria-hidden />
      <AlertDescription className="w-full min-w-0 justify-items-stretch gap-3 text-foreground">
        <p ref={textRef} tabIndex={-1}>
          Há outros clientes com este WhatsApp. Veja se é a mesma pessoa.
        </p>
        <RecordBlock query={query} headingRef={textRef}>
          {(matches) =>
            matches.length > 0 && (
              <ul aria-label="Clientes com este WhatsApp" className="space-y-2">
                {matches.map(({ id, name }) => (
                  <li key={id} className="flex flex-wrap items-center gap-x-3 gap-y-1">
                    <Link href={`/clientes/${id}`} className="min-w-0 text-primary underline wrap-anywhere">
                      {name}
                    </Link>
                    {MergeSheet && canManagePrivacy && (
                      <Button
                        variant="outline"
                        className="h-11 md:h-9"
                        onClick={(event) => {
                          setOther({ id, name });
                          merging.show(event.currentTarget);
                        }}
                      >
                        Unir cadastros{" "}<span className="sr-only">com {name}</span>
                      </Button>
                    )}
                  </li>
                ))}
              </ul>
            )
          }
        </RecordBlock>
        {!canManagePrivacy && (
          <p>
            {inAgency
              ? "Se for a mesma pessoa e você trouxe os dois, abra um dos cadastros e use “Unir com outro cadastro”. Se não, fale com quem administra a conta."
              : "Se for a mesma pessoa, peça ao titular da conta para unir os cadastros."}
          </p>
        )}
        <Button
          variant="outline"
          className="h-11 w-fit aria-disabled:opacity-50 md:h-9"
          aria-disabled={dismissing}
          onClick={() => {
            if (!dismissing) void confirmDismissal();
          }}
        >
          Não é repetido
        </Button>
        {MergeSheet && other && (
          <MergeSheet contact={{ id: customer.contact_id, name: customer.name }} other={other} sheet={merging.sheet} />
        )}
      </AlertDescription>
    </Alert>
  );
}
