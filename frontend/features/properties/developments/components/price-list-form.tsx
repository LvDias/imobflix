"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useId, useMemo, useRef, useState } from "react";
import { Controller, useForm, useFormContext, useWatch, type UseFormReturn } from "react-hook-form";
import { DateField } from "@/components/shared/date-field";
import { formatDay } from "@/components/shared/dates";
import { FormField } from "@/components/shared/form-field";
import { useAskBeforeClosing } from "@/components/shared/form-sheet";
import { LeaveDialog } from "@/components/shared/leave-dialog";
import { LoadFailure } from "@/components/shared/load-failure";
import { LoadingRows } from "@/components/shared/loading-rows";
import { formatMoney, parseMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { shownElement } from "@/components/shared/shown-element";
import { useActionId } from "@/components/shared/use-action-id";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { ApiError } from "@/lib/api/client";
import { useEarlyStep } from "@/lib/use-early-step";
import { RecordForm, RecordSheet, type RecordFormProps } from "../../record/components/record-form";
import type { Editor } from "../../record/components/use-editors";
import { mainFeatures } from "../../shared/format";
import {
  useDevelopmentWrites,
  type Development,
  type FloorPlan,
  type PriceListDetail,
} from "../api/use-developments";
import { readPriceList, usePriceListToEdit, usePriceListWrites } from "../api/use-price-lists";
import {
  countText,
  formFieldOf,
  keepTyped,
  noPrice,
  priceListSchema,
  toPriceList,
  toPriceListTerms,
  type PriceListValues,
} from "../schemas/price-list";
import { beforeAdjusting, type Adjusted } from "../schemas/price-adjustment";
import type { Imported, Way } from "../spreadsheet/prices";
import { AmountWay, howAmountsAre, ImportSteps, StepTitle, type ImportStep } from "./import-steps";
import { PriceAdjustment, type AdjustmentState } from "./price-adjustment";

export const correctButtonId = "corrigir-tabela";
export const nextListButtonId = "ver-proxima-tabela";

export type PriceListEditor = {
  // Undefined for a new one.
  listId: string | undefined;
  // A new one that starts from a spreadsheet.
  isImport: boolean;
  show: (opener: HTMLElement, listId?: string, field?: string) => void;
  showImport: (opener: HTMLElement) => void;
  onListSaved: () => void;
  editor: Editor;
};

// Without `sectionId`, inside "Todas as tabelas", the focus always goes back to the button.
export function usePriceListEditor(sectionId?: string): PriceListEditor {
  const [{ open, listId, field, isImport = false }, setEditing] = useState<{
    open: boolean;
    listId?: string;
    field?: string;
    isImport?: boolean;
  }>({ open: false });
  const opener = useRef<HTMLElement>(null);
  const isSaved = useRef(false);
  function start(button: HTMLElement, chosen: { listId?: string; field?: string; isImport?: boolean }) {
    opener.current = button;
    isSaved.current = false;
    setEditing({ open: true, ...chosen });
  }
  const show: PriceListEditor["show"] = (button, chosen, at) => start(button, { listId: chosen, field: at });
  return {
    listId,
    isImport,
    show,
    showImport: (button) => start(button, { isImport: true }),
    onListSaved() {
      isSaved.current = true;
    },
    editor: {
      field,
      show: (button) => show(button),
      sheet: {
        open,
        // The list stays while the sheet closes, or its title would change on the way out.
        onOpenChange: (next) => setEditing({ open: next, listId, field, isImport }),
        onCloseAutoFocus(event) {
          event.preventDefault();
          const landing =
            isSaved.current && sectionId
              ? (shownElement(`#${correctButtonId}`) ?? shownElement(`#${nextListButtonId}`))
              : null;
          const button = opener.current?.isConnected ? opener.current : null;
          (landing ?? button ?? (sectionId ? shownElement(`#${sectionId}`) : null))?.focus();
        },
      },
    },
  };
}

export function PriceListSheet({
  development,
  editor: { editor, listId, isImport, onListSaved },
}: {
  development: Development;
  editor: PriceListEditor;
}) {
  return (
    <RecordSheet
      title={listId ? "Corrigir tabela" : isImport ? "Importar planilha" : "Nova tabela"}
      roomy
      record={development}
      // The form reads it again by itself, and keeps what was typed.
      reload={async () => undefined}
      editor={editor}
    >
      {(props) => {
        const Form = isImport ? PriceListToImport : PriceListToEdit;
        return <Form {...props} listId={listId} onListSaved={onListSaved} />;
      }}
    </RecordSheet>
  );
}

type FormProps = RecordFormProps<Development> & {
  listId: string | undefined;
  imported?: Imported;
  // To the steps of the spreadsheet, with the last answer about its amounts.
  onBack?: (way: Way) => void;
  // The page was left meanwhile, and the spreadsheet with its choices is gone.
  isFileClosed?: boolean;
  onListSaved: () => void;
};

function PriceListToImport(props: FormProps) {
  const [imported, setImported] = useState<Imported>();
  const [step, setStep] = useState<ImportStep>({ name: "file" });
  function back(way: Way) {
    setImported(undefined);
    // With other amounts, the prices to choose from are others.
    setStep((now) =>
      (now.name === "plans" || now.name === "prices") && now.way !== way ? { ...now, name: "plans", way } : now,
    );
  }
  return (
    <>
      <ImportSteps
        plans={props.record.floor_plans}
        step={step}
        setStep={setStep}
        isDone={imported !== undefined}
        onDone={setImported}
      />
      {imported && <PriceListToEdit {...props} imported={imported} onBack={back} isFileClosed={step.name === "file"} />}
    </>
  );
}

// A new list starts from the last one: the one that waits, or the one of now.
const sourceOf = ({ next_price_list, price_list }: Development, listId: string | undefined) =>
  listId ?? (next_price_list ?? price_list)?.id;

function PriceListToEdit(props: FormProps) {
  const { record, listId } = props;
  // Kept here: the page that the person leaves and comes back to has what was typed, and must still have the form.
  const [read, setRead] = useState<PriceListDetail | null>();
  const query = usePriceListToEdit(record.id, sourceOf(record, listId), read === undefined);
  if (read === undefined && query.data !== undefined) setRead(query.data);
  // Until the form is there to ask it: closing would lose what was chosen in the steps.
  useAskBeforeClosing(Boolean(props.imported) && read === undefined);
  if (read !== undefined) return <PriceListForm {...props} source={read} />;
  if (query.isPending) return <LoadingRows rows={6} />;
  return (
    <LoadFailure retrying={query.isFetching} onRetry={() => void query.refetch()}>
      Não foi possível carregar a tabela.
    </LoadFailure>
  );
}

const onlyPlans = (plans: FloorPlan[], prices: PriceListValues["prices"]): PriceListValues["prices"] =>
  Object.fromEntries(plans.map(({ id }) => [id, prices[id] ?? noPrice]));

function savedText({ starts_on, ends_on, state }: PriceListDetail) {
  if (state === "earlier") return "Tabela salva em Todas as tabelas.";
  if (state === "waiting") return `Tabela salva. Ela entra em ${formatDay(starts_on)}.`;
  if (state === "expired" && ends_on) return `Tabela salva. Ela já venceu em ${formatDay(ends_on)}.`;
  return `Tabela salva. Vale desde ${formatDay(starts_on)}.`;
}

function PriceListForm({
  record: { id, ...opened },
  listId,
  imported,
  onBack,
  isFileClosed = false,
  onListSaved,
  source: firstSource,
  ...props
}: FormProps & { source: PriceListDetail | null }) {
  const actionIdOf = useActionId();
  const { refresh, reload } = useDevelopmentWrites();
  const { add, correct } = usePriceListWrites(id);
  const [{ plans, source, version }, setRead] = useState(() => ({
    plans: opened.floor_plans,
    source: firstSource,
    // The plans and the prices were read apart: the older of the two makes the API refuse a mix.
    version: Math.min(opened.catalog_version, firstSource?.catalog_version ?? opened.catalog_version),
  }));
  const planIds = useMemo(() => plans.map((plan) => plan.id), [plans]);
  const before = useMemo(() => toPriceList(plans, source, Boolean(listId)), [listId, plans, source]);
  // They stay in the list, and the API keeps their prices.
  const removed = useMemo(
    () => (listId ? (source?.prices.filter((price) => price.is_floor_plan_removed) ?? []) : []),
    [listId, source],
  );
  const needsPrice = removed.length === 0;
  const resolver = useMemo(() => zodResolver(priceListSchema(planIds, needsPrice)), [needsPrice, planIds]);
  const form = useForm<PriceListValues>({ resolver, defaultValues: before });
  const { isSubmitted } = form.formState;
  const isFilled = useRef(false);
  const isEarly = useEarlyStep(true, !imported);
  const [way, setWay] = useState<Way>(imported?.way ?? "thousands");
  const importedPrices = imported?.byWay[way];
  const adjustedRef = useRef<Adjusted>({});
  const [adjustment, setAdjustment] = useState<AdjustmentState>({ left: [], said: "" });

  // Over the values of the last list, so that they count as typed. Once: a page shown again runs this again.
  useEffect(() => {
    if (!imported || isFilled.current) return;
    isFilled.current = true;
    const values = Object.fromEntries(Object.entries(imported.byWay[imported.way]).map(([planId, price]) => [planId, price.values]));
    form.reset({ ...before, prices: onlyPlans(plans, values) }, { keepDefaultValues: true });
  }, [before, form, imported, plans]);

  // Only what is still as the spreadsheet brought it.
  function readAs(next: Way) {
    if (!imported) return;
    setWay(next);
    for (const { id: planId } of plans) {
      const old = imported.byWay[way][planId]?.values;
      const now = imported.byWay[next][planId]?.values;
      if (!old || !now) continue;
      for (const field of ["price", "down", "installment"] as const) {
        const path = `prices.${planId}.${field}` as const;
        if (form.getValues(path) !== old[field]) continue;
        form.setValue(path, now[field], { shouldDirty: true, shouldValidate: isSubmitted });
      }
    }
  }

  function isAsImported() {
    const now = form.getValues();
    if (now.starts_on !== before.starts_on || now.ends_on !== before.ends_on) return false;
    return plans.every(({ id: planId }) => {
      const brought = importedPrices?.[planId]?.values ?? noPrice;
      const { price, down, installment } = now.prices[planId] ?? noPrice;
      return price === brought.price && down === brought.down && installment === brought.installment;
    });
  }

  async function readAgain() {
    const development = await reload(id);
    if (!development) throw new Error("The development was not read");
    const sourceId = sourceOf(development, listId);
    let current: PriceListDetail | null = null;
    try {
      if (sourceId) current = await readPriceList(id, sourceId);
    } catch (error) {
      if (listId && error instanceof ApiError && error.status === 404) return false;
      throw error;
    }
    const now = toPriceList(development.floor_plans, current, Boolean(listId));
    const values = form.getValues();
    const { prices, planIds: takenBack, isAny } = beforeAdjusting(values.prices, adjustedRef.current);
    const typed = { ...values, prices };
    // A value of the spreadsheet stays also when it is the one of before, which somebody else may have changed.
    const kept = imported ? { ...typed, prices: onlyPlans(development.floor_plans, typed.prices) } : keepTyped(now, before, typed);
    setRead({
      plans: development.floor_plans,
      source: current,
      version: Math.min(development.catalog_version, current?.catalog_version ?? development.catalog_version),
    });
    // The percentage was over the prices of before: it has to be applied to the ones of now, on the same floor plans.
    if (Object.keys(adjustedRef.current).length > 0) {
      adjustedRef.current = {};
      setAdjustment({
        left: development.floor_plans.map((plan) => plan.id).filter((planId) => !takenBack.includes(planId)),
        said: isAny ? "A tabela mudou e o reajuste foi desfeito. Confira os preços antes de aplicar de novo." : "",
      });
    }
    // Before the reset, which forgets the fields until they are drawn again.
    form.setFocus("starts_on");
    form.reset(now);
    form.reset(kept, { keepDefaultValues: true });
    return true;
  }

  function showInField(error: unknown) {
    if (!(error instanceof ApiError) || error.status !== 422) return false;
    const field = formFieldOf(error.detail?.field, planIds);
    if (field) form.setError(field, { message: error.detail?.message }, { shouldFocus: true });
    return field !== undefined;
  }

  return (
    <RecordForm
      {...props}
      form={form}
      recordId={listId}
      keepsTyped
      savesOnlyOnButton
      isEarly={isEarly}
      onReload={readAgain}
      goneText="Esta tabela não existe mais. O que você digitou não foi salvo."
      onGone={() => void refresh(id)}
      isHandled={showInField}
      unconfirmed="Não deu para confirmar se a tabela foi salva. Confira em Plantas e preços antes de digitar de novo."
      saveLabel="Salvar tabela"
      done={(_, saved: PriceListDetail) => savedText(saved)}
      save={async (values) => {
        const body = { ...toPriceListTerms(values, planIds), catalog_version: version };
        const saved = await (listId ? correct(listId, body) : add({ ...body, action_id: actionIdOf(body) }));
        onListSaved();
        return saved;
      }}
      notice={
        <>
          <p className="text-sm text-muted-foreground">Os negócios já criados não mudam.</p>
          <Count form={form} before={before} planIds={planIds} compares={source !== null} />
        </>
      }
    >
      {imported && <StepTitle>Confira antes de salvar</StepTitle>}
      <p className="text-sm text-muted-foreground empty:hidden">
        {imported && "Os valores vieram da planilha, e nada foi salvo ainda. O que ela não trouxe ficou vazio."}
        {listId &&
          "Use para consertar um erro ou pôr o preço de uma planta nova. Se a construtora mudou os preços, crie uma nova tabela."}
        {!listId &&
          !imported &&
          source &&
          `Os valores vieram da tabela ${source.state === "waiting" ? "que começa em" : "de"} ${formatDay(source.starts_on)}. Mude o que mudou.`}
      </p>
      {imported?.example && (
        <AmountWay
          example={imported.example}
          legend={howAmountsAre}
          help="Trocar a resposta refaz os valores que você ainda não mudou."
          value={way}
          onValueChange={(next) => readAs(next as Way)}
        />
      )}
      <div className="grid grid-cols-1 items-start gap-6 sm:grid-cols-2">
        <DayField name="starts_on" label="Vale a partir de" />
        <DayField name="ends_on" label="Vale até (opcional)" help="O último dia ainda vale." />
      </div>
      {!listId && !imported && planIds.some((planId) => before.prices[planId].price) && (
        <PriceAdjustment plans={plans} adjustedRef={adjustedRef} state={adjustment} onStateChange={setAdjustment} />
      )}
      {plans.map((plan) => (
        <PlanPrices
          key={plan.id}
          plan={plan}
          before={before.prices[plan.id] ?? noPrice}
          notes={importedPrices?.[plan.id]?.notes}
        />
      ))}
      {removed.map(({ floor_plan_id, floor_plan_name, price_cents }) => (
        <p key={floor_plan_id} className="text-sm wrap-anywhere">
          {floor_plan_name} (planta removida): R$ {formatMoney(price_cents)}
        </p>
      ))}
      {onBack && <BackToSteps isAsImported={isAsImported} isFileClosed={isFileClosed} onBack={() => onBack(way)} />}
    </RecordForm>
  );
}

const changedHere = {
  title: "Descartar o que você mudou aqui?",
  description: "As datas e os preços que você digitou serão perdidos. As escolhas da planilha continuam.",
};
const fileClosed = {
  title: "Descartar estes preços?",
  description:
    "A planilha foi fechada quando você saiu da página. Para voltar, será preciso escolher o arquivo de novo.",
};

function BackToSteps({
  isAsImported,
  isFileClosed,
  onBack,
}: {
  isAsImported: () => boolean;
  isFileClosed: boolean;
  onBack: () => void;
}) {
  const { isSubmitting } = useFormContext().formState;
  const [asking, setAsking] = useState(false);
  const buttonRef = useRef<HTMLButtonElement>(null);
  return (
    <>
      <Button
        ref={buttonRef}
        type="button"
        variant="outline"
        className="h-11 aria-disabled:opacity-50 md:h-9"
        aria-disabled={isSubmitting}
        onClick={() => {
          if (isSubmitting) return;
          if (!isFileClosed && isAsImported()) onBack();
          else setAsking(true);
        }}
      >
        Voltar
      </Button>
      <LeaveDialog
        open={asking}
        onStay={() => setAsking(false)}
        onLeave={onBack}
        fallbackFocus={buttonRef}
        {...(isFileClosed ? fileClosed : changedHere)}
        leaveLabel="Descartar"
      />
    </>
  );
}

function DayField({ name, label, help }: { name: "starts_on" | "ends_on"; label: string; help?: string }) {
  const { control, formState } = useFormContext<PriceListValues>();
  return (
    <Controller
      control={control}
      name={name}
      render={({ field }) => (
        <DateField {...field} label={label} help={help} error={formState.errors[name]?.message} />
      )}
    />
  );
}

function PlanPrices({
  plan,
  before,
  notes,
}: {
  plan: FloorPlan;
  before: PriceListValues["prices"][string];
  notes: string[] | undefined;
}) {
  const notesId = useId();
  const { control, formState } = useFormContext<PriceListValues>();
  const errors = formState.errors.prices?.[plan.id];
  const price = useWatch({ control, name: `prices.${plan.id}.price` });
  const isChanged = before.price !== "" && parseMoney(price) !== parseMoney(before.price);
  const features = [mainFeatures(plan), plan.availability === "unavailable" && "Indisponível"].filter(Boolean);
  return (
    <FieldSet className="gap-3 border-t pt-4" aria-describedby={notes && notesId}>
      <FieldLegend variant="label" className="mb-0 wrap-anywhere">
        {plan.name}
        {features.length > 0 && (
          <span className="font-normal text-muted-foreground tabular-nums"> {features.join(" · ")}</span>
        )}
      </FieldLegend>
      {notes && (
        <ul id={notesId} className="space-y-1 text-sm text-muted-foreground tabular-nums">
          {notes.map((note) => (
            <li key={note}>{note}</li>
          ))}
        </ul>
      )}
      <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-3">
        <PriceField
          name={`prices.${plan.id}.price`}
          label="Preço"
          help={isChanged ? `Antes: R$ ${before.price}` : undefined}
          error={errors?.price?.message}
        />
        <PriceField name={`prices.${plan.id}.down`} label="Entrada (opcional)" error={errors?.down?.message} />
        <PriceField
          name={`prices.${plan.id}.installment`}
          label="Parcela por mês (opcional)"
          error={errors?.installment?.message}
        />
      </div>
      <p role="status" className="text-sm text-muted-foreground empty:sr-only">
        {before.price !== "" && !price.trim() && "Esta planta fica sem preço nesta tabela."}
      </p>
    </FieldSet>
  );
}

// Not `register`: it forgets the input of a page that is hidden, and leaving the field then would erase what was typed.
function PriceField({
  name,
  ...texts
}: {
  name: `prices.${string}.${keyof PriceListValues["prices"][string]}`;
  label: string;
  help?: string;
  error?: string;
}) {
  const { control } = useFormContext<PriceListValues>();
  return (
    <Controller
      control={control}
      name={name}
      render={({ field }) => <FormField {...texts}>{(props) => <MoneyField {...props} {...field} />}</FormField>}
    />
  );
}

// Waits for the typing to stop, or the screen reader would say each number.
function Count({
  form,
  before,
  planIds,
  compares,
}: {
  form: UseFormReturn<PriceListValues>;
  before: PriceListValues;
  planIds: string[];
  compares: boolean;
}) {
  const values = useWatch({ control: form.control, compute: (current: PriceListValues) => countText(current, before, planIds, compares) });
  const [shown, setShown] = useState(values);
  useEffect(() => {
    const timer = setTimeout(setShown, 700, values);
    return () => clearTimeout(timer);
  }, [values]);
  return (
    // Right above the footer of the sheet, which is 1px + 1rem + h-11 + 1rem high, less the 1.5rem of the padding under it.
    // With large text the footer is higher and leaves little room: there it does not stay on the screen.
    <p
      role="status"
      className="sticky bottom-[calc(3.25rem+1px)] -mx-4 mb-0 border-t bg-background px-4 py-2 text-sm text-muted-foreground tabular-nums empty:sr-only in-data-account-changed:static large-text:static"
    >
      {shown}
    </p>
  );
}
