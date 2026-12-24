import { useRef, useState } from "react";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import type { RuleTerms } from "../api/use-agency-rule";
import { AgencyRuleText, formatDays, ruleTextVersion } from "./agency-rule-text";

export const ruleChangedText = "A regra mudou. Leia de novo antes de aceitar.";

// The answer carries what this page drew, never what the API asks for: that is what the person read.
export function useRuleConsent(terms: RuleTerms | null | undefined, invitationId?: string) {
  const shown = terms ? `${terms.text_version}/${terms.hold_days}` : "";
  // A tick holds only for the terms it was given to: they may change on the screen when the person comes back to it.
  const [seen, setSeen] = useState(shown);
  const [marked, setMarked] = useState(false);
  const changed = seen !== shown;
  const ticked = marked && !changed;
  const [missing, setMissing] = useState(false);
  const [givenTo, setGivenTo] = useState(invitationId);
  if (givenTo !== invitationId) {
    setGivenTo(invitationId);
    setSeen(shown);
    setMarked(false);
    setMissing(false);
  }
  const boxRef = useRef<HTMLButtonElement>(null);
  const readable = !terms || terms.text_version === ruleTextVersion;
  return {
    readable,
    changed,
    answer: () => {
      if (!terms || !readable) return undefined;
      if (ticked) return { accepted: true, text_version: ruleTextVersion, hold_days: terms.hold_days };
      setMissing(true);
      boxRef.current?.focus();
      return null;
    },
    untick: () => setMarked(false),
    box: {
      ref: boxRef,
      checked: ticked,
      missing,
      onCheckedChange: (checked: boolean | "indeterminate") => {
        setMarked(checked === true);
        setSeen(shown);
        setMissing(false);
      },
    },
  };
}

export function RuleConsent({
  terms,
  heading,
  missingText,
  box: { missing, ...box },
}: {
  terms: RuleTerms;
  heading?: "h2" | "h3";
  missingText: string;
  box: ReturnType<typeof useRuleConsent>["box"];
}) {
  return (
    <>
      <AgencyRuleText version={terms.text_version} holdDays={terms.hold_days} heading={heading} />
      {terms.text_version === ruleTextVersion && (
        <div>
          <CheckboxRow
            {...box}
            label={`Li e aceito esta regra. O prazo dos negócios retidos é de ${formatDays(terms.hold_days)}.`}
            error={missing ? missingText : undefined}
          />
          <p className="pl-7 text-sm text-muted-foreground">
            Versão {ruleTextVersion} da regra. Você pode reler quando quiser, mesmo depois de sair.
          </p>
        </div>
      )}
    </>
  );
}
