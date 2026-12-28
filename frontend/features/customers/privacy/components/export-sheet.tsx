"use client";

import { TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormSheet, FormSheetFooter } from "@/components/shared/form-sheet";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { useFiles } from "@/features/customers/shared/api/use-files";
import { useIsInAgency } from "@/features/customers/shared/api/use-ownership";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { FileList } from "@/features/customers/shared/components/file-list";
import type { Person } from "@/features/customers/shared/components/privacy-slots";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { exportContact } from "../api/use-privacy";
import { ReferralTexts, referralTexts, type ReferralText } from "./referral-texts";
import { customers, goneText, type CustomerList } from "./use-final-write";

const listed = (codes: string[]) => new Intl.ListFormat("pt-BR").format(codes);
const listsRentalFiles = "O contrato e as vistorias das locações entram só como lista, com o tipo e a data.";
const opensRentalFiles = "Se a pessoa pedir o arquivo, abra e cubra os dados das outras pessoas antes de entregar.";
type Content = Awaited<ReturnType<typeof exportContact>>;
const revokeAfterMs = 40_000;

function download(content: Content) {
  const url = URL.createObjectURL(new Blob([JSON.stringify(content, null, 2)], { type: "application/json" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = "dados-do-cliente.json";
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), revokeAfterMs);
}

function exportFailure(error: Error, inAgency: boolean, list: CustomerList) {
  if (!(error instanceof ApiError)) return "Não foi possível preparar o arquivo. Tente de novo.";
  if (error.status === 429) {
    const minutes = Math.ceil((error.retryAfter ?? 0) / 60);
    const hours = Math.ceil(minutes / 60);
    const time =
      inAgency && minutes >= 60
        ? `${hours} ${hours === 1 ? "hora" : "horas"}`
        : `${minutes} ${minutes === 1 ? "minuto" : "minutos"}`;
    const wait = minutes > 0 ? `Tente de novo em ${time}.` : "Tente de novo mais tarde.";
    return inAgency
      ? `Você chegou ao limite de exportações, de 10 por hora e 50 por dia. ${wait}`
      : `Você chegou ao limite de 10 exportações por hora. ${wait}`;
  }
  if (error.status === 404) return goneText(list);
  if (error.status === 403) return failureText(error);
  return "Não foi possível preparar o arquivo. Tente de novo.";
}

export function ExportSheet({
  contact,
  list = customers,
  sheet,
}: {
  contact: Person;
  list?: CustomerList;
  sheet: SheetControl["sheet"];
}) {
  const runningRef = useRef<AbortController>(undefined);
  return (
    <FormSheet
      title={`Exportar dados de ${contact.name}`}
      startsAtTitle
      {...sheet}
      onOpenChange={(open) => {
        if (!open) runningRef.current?.abort();
        sheet.onOpenChange(open);
      }}
    >
      <ExportForm contactId={contact.id} list={list} runningRef={runningRef} />
    </FormSheet>
  );
}

function ExportForm({
  contactId,
  list,
  runningRef,
}: {
  contactId: string;
  list: CustomerList;
  runningRef: React.RefObject<AbortController | undefined>;
}) {
  const inAgency = useIsInAgency();
  const { isOn: hasProperties, canRead: readsProperties, canReadDevelopments, canReadUnits } = usePropertyAccess();
  const [pending, setPending] = useState(false);
  const [failure, setFailure] = useState<string>();
  const [unopenable, setUnopenable] = useState(0);
  // The codes of the properties whose rental has a text that the file leaves out.
  const [unread, setUnread] = useState<string[]>([]);
  const [removed, setRemoved] = useState<string[]>([]);
  const [referred, setReferred] = useState<string[]>([]);
  const [typed, setTyped] = useState<ReferralText[]>([]);
  // Waits for "Baixar mesmo assim", only here: closing the sheet or leaving the page lets go of it.
  const [waiting, setWaiting] = useState<Content>();
  // With the area off nothing speaks of rentals before the file shows that there is one.
  const [hasRentals, setHasRentals] = useState(false);

  useEffect(
    () => () => {
      runningRef.current?.abort();
      runningRef.current = undefined;
      setPending(false);
      setWaiting(undefined);
      setTyped([]);
    },
    [runningRef],
  );

  function save(content: Content) {
    download(content);
    toast.success("Arquivo baixado.");
    setWaiting(undefined);
    setUnopenable(content.files_of_removed_deals);
    setHasRentals(!hasProperties && Boolean(content.rentals?.length));
    setReferred([
      ...(content.referral ? ["Esta pessoa"] : []),
      ...(content.property_referrals?.some(({ recorded_at }) => recorded_at) ? ["Um imóvel desta pessoa"] : []),
    ]);
    const rentals = content.rentals?.filter((rental) => rental.has_ending_reason || rental.has_adjustment_index) ?? [];
    const codesOf = (some: typeof rentals) => [...new Set(some.map(({ property_code }) => property_code))];
    setUnread(codesOf(rentals));
    setRemoved(codesOf(rentals.filter(({ is_removed }) => is_removed)));
  }

  async function prepare() {
    if (runningRef.current) return;
    const attempt = new AbortController();
    runningRef.current = attempt;
    setPending(true);
    setFailure(undefined);
    setUnopenable(0);
    setUnread([]);
    setHasRentals(false);
    setReferred([]);
    setTyped([]);
    try {
      const content = await exportContact(contactId, attempt.signal);
      if (!attempt.signal.aborted) {
        const texts = referralTexts(content);
        setTyped(texts);
        if (texts.length > 0) setWaiting(content);
        else save(content);
      }
    } catch (error) {
      if (!attempt.signal.aborted && error instanceof Error) setFailure(exportFailure(error, inAgency, list));
    }
    if (runningRef.current !== attempt) return;
    runningRef.current = undefined;
    setPending(false);
  }

  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (waiting) save(waiting);
        else void prepare();
      }}
    >
      {failure && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{failure}</FormAlert>
        </div>
      )}
      {(unopenable > 0 || unread.length > 0 || hasRentals || referred.length > 0 || typed.length > 0) && (
        <div key={waiting ? "before" : "after"} ref={focusOnMount} tabIndex={-1} className="space-y-3">
          {unopenable > 0 && (
            <Alert role="note">
              <TriangleAlert className="text-warning!" aria-hidden />
              <AlertDescription className="text-foreground">
                {unopenable === 1
                  ? "1 arquivo de negócio removido não pode ser aberto aqui."
                  : `${unopenable} arquivos de negócios removidos não podem ser abertos aqui.`}{" "}
                Fale com o suporte.
              </AlertDescription>
            </Alert>
          )}
          {hasRentals && (
            <Alert role="note">
              <TriangleAlert className="text-warning!" aria-hidden />
              <AlertDescription className="text-foreground">{listsRentalFiles}</AlertDescription>
            </Alert>
          )}
          {referred.map((who) => (
            <Alert key={who} role="note">
              <TriangleAlert className="text-warning!" aria-hidden />
              <AlertDescription className="text-foreground">
                {who} chegou por indicação. O arquivo diz que a conta sabe quem indicou, mas não traz o nome. Se ela
                perguntar quem foi, não informe o nome por enquanto: ele é dado de outra pessoa.
              </AlertDescription>
            </Alert>
          ))}
          {typed.length > 0 && <ReferralTexts texts={typed} />}
          {unread.length > 0 && (
            <Alert role="note">
              <TriangleAlert className="text-warning!" aria-hidden />
              <AlertDescription className="text-foreground">
                O índice de reajuste e o motivo do encerramento das locações não vão no arquivo, porque podem falar de
                outra pessoa. Confira em {listed(unread)} e entregue à parte o que for desta pessoa.
                {removed.length === 1 && ` O imóvel ${removed[0]} foi removido: restaure antes de conferir.`}
                {removed.length > 1 && ` Os imóveis ${listed(removed)} foram removidos: restaure antes de conferir.`}
              </AlertDescription>
            </Alert>
          )}
        </div>
      )}
      <div className="space-y-2 text-sm">
        <p>
          O arquivo reúne os dados desta pessoa que estão nesta conta, inclusive documentos sem máscara. Entregue só a ela.
        </p>
        <p>
          Quando há outra pessoa no negócio, os arquivos dele que não estão no nome desta não entram, nem como lista.
          {inAgency && " O pedido escrito da pessoa, anexado em Pedir para apagar, também não entra."}
        </p>
        {hasProperties && (
          <p>
            {listsRentalFiles}
            {/* Who does not open the property does not open them either. */}
            {readsProperties && ` ${opensRentalFiles}`}
          </p>
        )}
        {readsProperties && (
          <p>
            Vão também os imóveis de que é proprietário, inclusive os removidos, com endereço, matrícula, preços,
            descrição e anotações, e as autorizações para anunciar que esta pessoa deu. As fotos e os arquivos dos
            imóveis entram só como lista, sem o conteúdo: abra cada um no imóvel e cubra os dados de outras pessoas antes
            de entregar. Os de um imóvel removido só abrem depois de restaurar o imóvel. Quando o imóvel tem outro
            proprietário, a descrição e as anotações podem citar essa pessoa: revise antes de entregar.
          </p>
        )}
        {readsProperties && (
          <p>
            Vão também as locações em que esta pessoa é ou foi proprietária, inquilina ou fiadora, sem os dados das outras
            partes.
          </p>
        )}
        {canReadDevelopments && (
          <p>
            {canReadUnits
              ? "Os negócios vão com o empreendimento, a planta, a unidade e as reservas deles."
              : "Os negócios vão com o empreendimento e a planta."}
          </p>
        )}
        <p>A exportação fica registrada na auditoria.</p>
      </div>
      {/* The files of a removed customer cannot be listed. */}
      {list === customers && <Files contactId={contactId} />}
      {/* Another button, which does not take the second press of a double one. */}
      <FormSheetFooter key={waiting ? "anyway" : "first"} dirty={false} pending={pending} pendingLabel="Preparando…">
        {waiting ? "Baixar mesmo assim" : "Baixar arquivo"}
      </FormSheetFooter>
    </form>
  );
}

function Files({ contactId }: { contactId: string }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { query, reload } = useFiles({ contact_id: contactId });
  return (
    <section aria-labelledby="arquivos-da-pessoa" className="space-y-3">
      <h3 id="arquivos-da-pessoa" ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        Arquivos desta pessoa
      </h3>
      <p className="text-sm">O arquivo baixado lista estes arquivos, mas não os contém. Abra cada um para entregar.</p>
      <RecordBlock query={query} headingRef={headingRef}>
        {(files) => <FileList files={files} headingRef={headingRef} onGone={reload} />}
      </RecordBlock>
    </section>
  );
}
