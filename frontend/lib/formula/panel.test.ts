import { describe, expect, it } from "vitest";
import { calculate, MAX_FORMULAS, MAX_ROWS, MAX_STEPS, toSaved, toTyped, type Card, type Result, type Source, type SourceValue, type Unit } from "./panel";
import { refuseLoosePercent } from "./percent";
import { tokensOf, treeOf } from "./read";

const ready = { state: "ready", isPartial: false } as const;
const money = (value: SourceValue): Source => ({ ...ready, unit: "money", value });
const count = (value: SourceValue): Source => ({ ...ready, unit: "number", value });
const expenses = (rows: SourceValue[][], isWhole = true): Source => ({
  ...ready,
  unit: "money",
  value: 100_000,
  isWhole,
  main: "Valor",
  columns: [
    { name: "Categoria", unit: "text", isPerson: false },
    { name: "Valor", unit: "money", isPerson: false },
    { name: "Parte", unit: "percent", isPerson: false },
    { name: "Cliente", unit: "text", isPerson: true },
  ],
  rows,
});
const list = expenses([
  ["Combustível", 25_000, "25", "Bia"],
  ["combustível ", 5_050, "5.5", "Bia"],
  ["Aluguel", 69_950, "69.5", "Caio"],
  ["Outros", null, null, "Caio"],
]);

const sources: Card[] = [
  { id: "r", title: "Receitas", source: money(1_000_000) },
  { id: "d", title: "Despesas", source: money(400_001) },
  { id: "n", title: "Negócios", source: count(3) },
  { id: "z", title: "Zero", source: money(0) },
  { id: "e", title: "Sem valor", source: money(null) },
  { id: "l", title: "Por categoria", source: list },
];

const formula = (id: string, text: string, unit: Unit = "number"): Card => ({ id, title: id, formula: text, unit });
const one = (text: string, unit: Unit = "number", cards = sources) => calculate([...cards, formula("f", text, unit)]).get("f")!;
const units = (result: Result) => (result.state === "ready" && "units" in result.value ? result.value.units : result);
const message = (result: Result) => ("message" in result ? result.message : result);
/** What the person reads after typing it. */
function typed(text: string, cards = sources) {
  const saved = toSaved(text, "f", [...cards, formula("f", "=1")]);
  return "message" in saved ? saved.message : message(one(saved.saved, "number", cards));
}

describe("the calculation", () => {
  it.each([
    ["=1+2*3", 700],
    ["(1+2)*3", 900],
    ["=2--3", 500],
    ["=-6%*100", -600],
    ["=1+10%", 110],
    ["=100%-10%", 90],
    ["=100*110%", 11_000],
    ["=SE(0,1+0,2=0,3;1;0)", 100],
    ["=1/3*3", 100],
    ["=SE(1/3+1/3+1/3=1;1;0)", 100],
    ["=soma(1;2;3)", 600],
    ["=media(1;2)", 150],
    ["=MÍNIMO(3;-2;1)", -200],
    ["=maximo(3;-2;1)", 300],
    ["=cont.num(3;-2;1)", 300],
    ["=ARRED(2,345;2)", 235],
    ["=ARRED(-2,5;0)", -300],
    ["=ARRED(1,23456;4)*10000", 1_234_600],
    ["=SE(1<>1;1;SE(2>=2;5;6))", 500],
    ['=SE("Á "="á";1;0)', 100],
    ["=1/8", 13],
    ["=-1/8", -13],
  ])("%s", (text, expected) => expect(units(one(text))).toBe(expected));

  it("reads the cards", () => {
    expect(units(one("={r}-{d}", "money"))).toBe(599_999);
    expect(units(one("={d}/{r}", "percent"))).toBe(4_000);
    expect(units(one("={r}*6%", "money"))).toBe(60_000);
    expect(units(one("={r}/{n}", "money"))).toBe(333_333);
    expect(one('=SE({r}>{d};"Meta batida";"Falta")')).toMatchObject({ value: { text: "Meta batida" } });
  });

  it("reads the lists, without the rows that have no value", () => {
    expect(units(one("=SOMA({l})", "money"))).toBe(100_000);
    expect(units(one("={l}", "money"))).toBe(100_000);
    expect(units(one("=CONT.NÚM({l}.valor)"))).toBe(300);
    expect(units(one("=MÁXIMO({l};{r})", "money"))).toBe(1_000_000);
    expect(units(one("=SOMA({l}.Parte)", "percent"))).toBe(10_000);
    expect(units(one('=SOMASE({l}.Categoria;"COMBUSTÍVEL";{l}.Valor)', "money"))).toBe(30_050);
    expect(units(one('=SOMASE({l}.Categoria;"<>Aluguel";{l})', "money"))).toBe(30_050);
    expect(units(one('=SOMASE({l}.Valor;">=250";{l}.Valor)', "money"))).toBe(94_950);
    expect(units(one('=SOMASE({l}.Parte;"<10%";{l}.Valor)', "money"))).toBe(5_050);
    expect(units(one("=SOMASE({l}.Valor;50,5;{l}.Valor)", "money"))).toBe(5_050);
  });

  it("says when no row has the text", () => {
    expect(one('=SOMASE({l}.Categoria;"Mercado";{l}.Valor)', "money")).toMatchObject({
      value: { units: 0 },
      notes: ['Nenhuma linha é "Mercado".'],
    });
  });

  it("says it too when the text is the one left out, and only then", () => {
    const but = (text: string) => one(`=SOMASE({l}.Categoria;"<>${text}";{l}.Valor)`, "money");
    expect(but("Alugel")).toMatchObject({ value: { units: 100_000 }, notes: ['Nenhuma linha é "Alugel".'] });
    expect(but(" aluguel")).toMatchObject({ value: { units: 30_050 }, notes: [] });
  });

  it.each(["\u200b", "\u2060", "\ufeff"])("does not tell apart a text with %j, typed or in the list", (unseen) => {
    const saved = toSaved(`=SOMASE([Por categoria].Categoria;“Alu${unseen}guel”;[Por categoria].Valor)+1`, "f", [...sources, formula("f", "=1")]);
    expect(saved).toEqual({ saved: '=SOMASE({l}.Categoria;"Aluguel";{l}.Valor)+1' });
    const pasted: Card[] = [{ id: "l", title: "l", source: expenses([[`Alu${unseen}guel`, 100, "1", ""], ["Outros", 200, "1", ""]]) }];
    for (const [text, expected] of [["Aluguel", 100], ["<>Aluguel", 200], [`<>Alu${unseen}guel`, 200]] as const)
      expect(one(`=SOMASE({l}.Categoria;"${text}";{l}.Valor)`, "money", pasted)).toMatchObject({ value: { units: expected }, notes: [] });
  });

  it.each([
    ["=40,000", 4_000, "Lemos 40,000 como 40. Para 40.000, escreva 40000."],
    ["=12,500*2", 2_500, "Lemos 12,500 como 12,5. Para 12.500, escreva 12500."],
    ["=100,000", 10_000, "Lemos 100,000 como 100. Para 100.000, escreva 100000."],
    ["=1,234", 123, "Lemos 1,234 com três casas decimais. Para 1.234, escreva 1234."],
    ["=SE(1=1;1;40,000)", 100, "Lemos 40,000 como 40. Para 40.000, escreva 40000."],
    ['=SOMASE({l}.Valor;">40,000";{l}.Valor)', 100_000, "Lemos 40,000 como 40. Para 40.000, escreva 40000."],
  ])("says how it read a comma that may be of thousands: %s", (text, expected, note) => {
    const result = one(text, text.includes("{l}") ? "money" : "number");
    expect(result).toMatchObject({ value: { units: expected }, notes: [note] });
  });

  it.each(["=0,125", "=12,125%", "=1234,567", "=40,00", "=1,2345", "=40000", '=SE("40,000"="a";1;2)', '=SOMASE({l}.Parte;">12,125%";{l}.Valor)'])(
    "says nothing of a decimal: %s",
    (text) => expect(one(text)).toMatchObject({ notes: [] }),
  );

  it("calculates only the part of SE that is used", () => {
    expect(units(one("=SE({z}=0;0;{r}/{z})"))).toBe(0);
  });

  it("hands over money as it is shown, and the rest with more places", () => {
    const cards = [...sources, formula("third", "=100/3", "money"), formula("exact", "=100/3")];
    expect(units(one("={third}*3", "money", cards))).toBe(9_999);
    expect(units(one("={exact}*3", "money", cards))).toBe(10_000);
  });

  it("rounds half a cent away from zero, as the server", () => {
    const half = [{ id: "c", title: "c", source: money(1) }, { id: "m", title: "m", source: money(-1) }];
    expect(units(one("={c}/2", "money", half))).toBe(1);
    expect(units(one("={m}/2", "money", half))).toBe(-1);
    expect(units(one("={c}*0,49", "money", half))).toBe(0);
  });
});

describe("what the person reads when it is wrong", () => {
  it.each([
    ["", "Escreva uma fórmula, como =[Receitas]-[Gastos]."],
    ["=", "Escreva uma fórmula, como =[Receitas]-[Gastos]."],
    ["=PROCV(1;2)", "Não conhecemos a função PROCV. Veja a lista de funções."],
    ["=sum(1;2)", "Use SOMA em vez de SUM."],
    ["=SOMA(1, 2)", "Separe os itens com ponto e vírgula."],
    ["=1.234,56", "Escreva o número sem ponto e com vírgula nos centavos: 1234,56."],
    ["=(1+2", "Falta fechar um parêntese."],
    ['=SE(1=1;"a;2)', "Falta fechar as aspas."],
    ["=[Receitas", "Falta fechar o colchete do nome do cartão."],
    ["=SE(1=1;2)", "SE precisa de três itens: condição; então; senão."],
    ["=SOMA()", "SOMA precisa de 1 a 30 itens."],
    ["=1+", "A fórmula está incompleta."],
    ["=1+*2", 'Não entendemos a fórmula perto de "*".'],
    ["=1 2", 'Não entendemos a fórmula perto de "2".'],
    ["=1#2", 'Não entendemos a fórmula perto de "#2".'],
    ["={r}", 'Não entendemos a fórmula perto de "{r}".'],
    ['=SE("{r}"="a";1;2)', 'Não entendemos a fórmula perto de "{r}".'],
    ["=Receitas", 'Se "Receitas" é um cartão, escreva o nome inteiro entre colchetes: [Receitas].'],
    ["=[Receita]", 'Não há um cartão chamado "Receita" neste painel.'],
    ['=1+"a"', "Aqui precisa ser um número."],
    ["=1=1", "Use a comparação dentro de SE."],
    ["=SE(1<2<3;1;2)", 'Não entendemos a fórmula perto de "<".'],
    ["=SE(1;1;2)", "A condição de SE precisa de uma comparação, como [Receitas]>0."],
    ['=SE(1="a";1;2)', "Compare texto com texto e número com número."],
    ["=ARRED(1;5)", "ARRED aceita de 0 a 4 casas."],
    ["=1/0", "Não dá para dividir por zero. Use SE para tratar esse caso."],
    ["=[Sem valor]", '"Sem valor" ainda não tem valor.'],
    ["=[Por categoria].Valor", '"Por categoria" tem várias linhas. Use SOMA ou outra função.'],
    ["=SOMA([Por categoria].Categoria)", "Aqui precisa ser um número."],
    ["=SOMA([Por categoria].Total)", 'O cartão "Por categoria" não tem a coluna "Total".'],
    ["=SOMA([Receitas].Valor)", 'O cartão "Receitas" não tem a coluna "Valor".'],
    ['=SOMASE([Por categoria].Categoria;"Comb*";[Por categoria].Valor)', "Escreva o texto inteiro, sem * nem ?."],
    ['=SOMASE([Por categoria].Valor;"muito";[Por categoria].Valor)', "Compare texto com texto e número com número."],
    ["=SOMASE([Receitas];1;[Receitas])", "SOMASE precisa de duas colunas do mesmo cartão."],
    ["=[f]", "Esta fórmula depende dela mesma: f → f."],
  ])("%s", (text, expected) => expect(typed(text)).toBe(expected));

  it.each([
    ["=[Receitas]-10%", "Para tirar 10%, escreva [Receitas]*(1-10%)."],
    ["=[Receitas] + 12,5 %", "Para somar 12,5%, escreva [Receitas]*(1+12,5%)."],
    ["=10%+[Receitas]", "Para somar 10%, escreva [Receitas]*(1+10%)."],
    ["=[Receitas]-(10%)", "Para tirar 10%, escreva [Receitas]*(1-10%)."],
    ["=10%+-[Receitas]", "Para somar 10%, escreva (a conta)*(1+10%)."],
    ["=[Receitas]+-10%", "Para tirar 10%, escreva [Receitas]*(1-10%)."],
    ["=[Receitas]-[Despesas]-10%", "Para tirar 10%, escreva (a conta)*(1-10%)."],
    ["=[Receitas]/2-10%", "Para tirar 10%, escreva (a conta)*(1-10%)."],
    ["=SE(1=1; 0; [Receitas]-5%)", "Para tirar 5%, escreva [Receitas]*(1-5%)."],
    ["=SOMA([Por categoria])-10%", "Para tirar 10%, escreva (a conta)*(1-10%)."],
    ["=40000-10%", "Para tirar 10%, escreva 40000*(1-10%)."],
    ["=SOMA([Receitas];-10%)", "Para tirar 10%, escreva [Receitas]*(1-10%)."],
    ["=SOMA([Receitas];[Despesas];10%)", "Para somar 10%, escreva (a conta)*(1+10%)."],
    ["=[Receitas]-SE([Receitas]>[Despesas];10%;5%)", "Para tirar uma porcentagem, escreva [Receitas]*(1-(a porcentagem))."],
    ["=CONT.NÚM([Por categoria].Parte)+10%", "Para somar 10%, escreva (a conta)*(1+10%)."],
  ])("a percentage alone beside money: %s", (text, expected) => expect(typed(text)).toBe(expected));

  describe("a card shown as a percentage", () => {
    const cards = [
      ...sources,
      formula("Imposto", "=6%", "percent"),
      formula("Margem", "={d}/{r}", "percent"),
      formula("Meta", "=30"),
      formula("Meta certa", "=30%", "percent"),
    ];
    const asPercent = (name: string) => `Para comparar uma porcentagem com [${name}], esse cartão precisa mostrar uma porcentagem, como 30%.`;
    it.each([
      ["=[Receitas]-[Imposto]", "Para tirar [Imposto], escreva [Receitas]*(1-[Imposto])."],
      ["=[Receitas]+-[Imposto]", "Para tirar [Imposto], escreva [Receitas]*(1-[Imposto])."],
      ["=40000+[Imposto]", "Para somar [Imposto], escreva 40000*(1+[Imposto])."],
      ["=[Receitas]/[Negócios]-10%", "Para tirar 10%, escreva (a conta)*(1-10%)."],
      ["=[Negócios]/[Receitas]+[Imposto]", "Para somar [Imposto], escreva (a conta)*(1+[Imposto])."],
      ["=[Margem]+5", "Para usar 5%, escreva 5%."],
      ['=SE([Margem]>30;"Boa";"Baixa")', "Para comparar com 30%, escreva 30%."],
      ['=SE([Margem]>[Meta];"Boa";"Baixa")', asPercent("Meta")],
      ['=SE([Receitas]<[Margem];"Boa";"Baixa")', asPercent("Receitas")],
      ["=SOMASE([Por categoria].Parte;[Meta];[Por categoria].Valor)", asPercent("Meta")],
      ['=SE(12,5<=[Margem];"Boa";"Baixa")', "Para comparar com 12,5%, escreva 12,5%."],
      ['=SE([Margem]-10%>-5;"Boa";"Baixa")', "Para comparar com -5%, escreva -5%."],
      ['=SOMASE([Por categoria].Parte;">30";[Por categoria].Valor)', "Para comparar com 30%, escreva 30%."],
      ["=SOMASE([Por categoria].Parte;25;[Por categoria].Valor)", "Para comparar com 25%, escreva 25%."],
    ])("%s", (text, expected) => expect(typed(text, cards)).toBe(expected));

    it.each([
      ["={Margem}-{Imposto}", 34],
      ["={r}*(1-{Imposto})", 940_000],
      ["={r}*{Imposto}-{d}", -340_001],
      ["=SE({Margem}>30%;1;0)", 100],
      ["=SE({Margem}>0;1;0)", 100],
      ["=SE({Margem}>{Meta certa};1;0)", 100],
      ["=SE({Margem}>{Meta}/100;1;0)", 100],
      ["=SE({r}>{Meta};1;0)", 100],
      ["=SE({Margem}<=1;1;0)", 100],
      ["=SE({Margem}*100>30;1;0)", 100],
      ["=1-{Margem}", 60],
      ["={r}/{d}-{Imposto}", 244],
      ["={n}/{n}-10%", 90],
      ['=SOMASE({l}.Parte;"<150%";{l}.Valor)', 100_000],
    ])("still calculates %s", (text, expected) => expect(units(one(text, "number", cards))).toBe(expected));

    it.each([
      ["=SE(({r}-{d})/{r}>30;1;0)", ["Se 30 é uma porcentagem, escreva 30%."]],
      ["=SE(30<ARRED({d}/{r};2);1;0)", ["Se 30 é uma porcentagem, escreva 30%."]],
      ["=SE({r}/{d}-1>=2;1;0)", ["Se 2 é uma porcentagem, escreva 2%."]],
      ["=SE({r}/{d}>1,5;1;0)", ["Se 1,5 é uma porcentagem, escreva 1,5%."]],
      ["=SE({d}/{r}>30%;1;0)", []],
      ["=SE({d}/{r}>1;1;0)", []],
      ["=SE({d}/{r}*100>30;1;0)", []],
      ["=SE({r}/{n}>30;1;0)", []],
      ["=SE({n}/{n}>30;1;0)", []],
    ])("only warns of money divided by money: %s", (text, notes) => expect(one(text, "number", cards)).toMatchObject({ state: "ready", notes }));

    it("is not judged before it is read", () => {
      const loading: Card[] = [...sources, { id: "x", title: "x", source: { state: "loading" } }];
      expect(toSaved("=[x]-10%", "f", [...loading, formula("f", "=1")])).toEqual({ saved: "={x}-10%" });
    });
  });

  it("takes a percentage from another one, and from a number that is typed", () => {
    const cards = [...sources, formula("Margem", "={d}/{r}", "percent")];
    expect(toSaved("=[Margem]-10%", "f", [...cards, formula("f", "=1")])).toEqual({ saved: "={Margem}-10%" });
    expect(units(one("={Margem}-10%", "percent", cards))).toBe(3_000);
    expect(units(one("={d}/{r}-10%", "percent"))).toBe(3_000);
    expect(units(one("={r}*(1-10%)", "money"))).toBe(900_000);
    expect(units(one("={r}-{r}*10%", "money"))).toBe(900_000);
  });

  it("says it in the card too, when a percentage that was cited is now money", () => {
    expect(units(one("={x}-10%", "money", [formula("x", "=1", "percent")]))).toBe(90);
    expect(message(one("={x}-10%", "money", [formula("x", "=1", "money")]))).toBe("Para tirar 10%, escreva [x]*(1-10%).");
  });

  it("does not take an empty list for zero, except to add or count", () => {
    const empty: Card[] = [{ id: "l", title: "l", source: expenses([]) }];
    for (const name of ["MÉDIA", "MÍNIMO", "MÁXIMO"]) expect(message(one(`=${name}({l})`, "number", empty))).toBe("Não há números para calcular.");
    for (const name of ["SOMA", "CONT.NÚM"]) expect(units(one(`=${name}({l})`, "number", empty))).toBe(0);
  });

  it("does not add part of a list, but knows its total", () => {
    const cut: Card[] = [{ id: "l", title: "Maiores", source: expenses([["a", 1, "1", ""]], false) }];
    expect(message(one("=SOMA({l})", "money", cut))).toBe('"Maiores" mostra só uma parte. Use um cartão com a lista inteira.');
    expect(units(one("={l}", "money", cut))).toBe(100_000);
  });

  it("never sees a column that says who a person is", () => {
    const expected = 'O cartão "Por categoria" não tem a coluna "Cliente".';
    expect(typed('=SOMASE([Por categoria].Cliente;"Bia";[Por categoria].Valor)')).toBe(expected);
  });

  it("refuses a number that floating point already changed", () => {
    for (const value of [0.1, 2 ** 53, "1e3", "1.5"])
      expect(message(one("={x}", "money", [{ id: "x", title: "x", source: money(value) }]))).toBe('"x" não carregou.');
  });
});

describe("a card without its number", () => {
  const with_ = (state: "denied" | "failed" | "loading") => [...sources, { id: "x", title: "Livro", source: { state } } as Card];
  const places = [
    "={x}",
    "=SE({x}>0;1;2)",
    "=SE(1=1;1;{x})",
    "=SE(1=2;{x};1)",
    "=CONT.NÚM({x})",
    "=SOMASE({x}.Categoria;1;{x})",
    "=SOMASE({l}.Valor;{x};{l})",
    "=1/0+{x}",
    "=0*{x}",
  ];
  const chain = (cards: Card[]) => [...cards, formula("a", "=SE(1=1;1;{x})"), formula("b", "={a}*0")];

  it.each(places)("%s", (text) => {
    expect(one(text, "number", with_("denied"))).toEqual({ state: "denied", message: "Você não tem mais acesso a estes dados." });
    expect(one(text, "number", with_("failed"))).toEqual({ state: "failed", message: '"Livro" não carregou.' });
    expect(one(text, "number", with_("loading"))).toEqual({ state: "loading" });
  });

  it("stops every formula that depends on it, however far", () => {
    expect(one("=SE(1=1;1;{b})", "number", chain(with_("denied"))).state).toBe("denied");
    expect(one("={b}", "number", chain(with_("failed")))).toEqual({ state: "failed", message: '"Livro" não carregou.' });
    expect(one("={b}", "number", chain(with_("loading"))).state).toBe("loading");
  });

  it("is without access before anything else", () => {
    const cards: Card[] = [...with_("denied"), { id: "y", title: "y", source: { state: "failed" } }, { id: "w", title: "w", source: { state: "loading" } }];
    expect(one("={y}+{w}+{gone}+{x}", "number", cards).state).toBe("denied");
  });

  it("carries along that a card does not cover everything", () => {
    const partial: Card[] = [{ id: "x", title: "x", source: { ...ready, isPartial: true, unit: "money", value: 1 } }];
    expect(one("=SE(1=1;1;{b})", "number", chain(partial))).toMatchObject({ state: "ready", isPartial: true });
    expect(one("={r}")).toMatchObject({ isPartial: false });
  });

  it("says that a card was removed, and which formula to fix first", () => {
    expect(message(one("={gone}"))).toBe("Um cartão usado aqui foi removido. Edite a fórmula.");
    expect(message(one("={wrong}", "number", [formula("wrong", "=1/0")]))).toBe('Corrija antes a fórmula de "wrong".');
  });
});

describe("cards that cite each other", () => {
  it("refuses to save the way back", () => {
    const cards = [formula("a", "=1"), formula("b", "={a}"), formula("c", "={b}")];
    expect(toSaved("=[c]", "a", cards)).toEqual({ message: "Esta fórmula depende dela mesma: a → c → b → a." });
    expect(toSaved("=[b]", "c", cards)).toEqual({ saved: "={b}" });
  });

  it("stops only the ones of the way, when two tabs saved it", () => {
    const results = calculate([formula("a", "={b}"), formula("b", "={a}"), formula("c", "={a}"), formula("d", "=1")]);
    expect(message(results.get("a")!)).toBe("Esta fórmula depende dela mesma: a → b → a.");
    expect(message(results.get("b")!)).toBe("Esta fórmula depende dela mesma: b → a → b.");
    expect(message(results.get("c")!)).toBe('Corrija antes a fórmula de "a".');
    expect(units(results.get("d")!)).toBe(100);
  });
});

describe("the names of the cards", () => {
  const cards: Card[] = [
    { id: "1", title: "Receitas", source: money(1) },
    { id: "2", title: "receitas", source: money(2) },
    { id: "3", title: "Meta [2027] {x}", source: money(3) },
    formula("f", "=1"),
  ];

  it("goes to the ids and back, with the quotes of the phone made straight", () => {
    const text = "= SE([Receitas]>[receitas (2)]; “sim”; [Meta (2027) {x}])";
    expect(toSaved(text, "f", cards)).toEqual({ saved: '= SE({1}>{2}; "sim"; {3})' });
    expect(toTyped('= SE({1}>{2}; "sim"; {3})', cards)).toBe('= SE([Receitas]>[receitas (2)]; "sim"; [Meta (2027) {x}])');
    expect(toTyped("={gone}", cards)).toBe("=[cartão removido]");
  });

  it("never links a card that was removed to one that has that title", () => {
    const named = [...cards, { id: "9", title: "Cartão removido", source: money(9) }];
    const text = toTyped("={gone}+{9}", named);
    expect(text).toBe("=[cartão removido (2)]+[Cartão removido]");
    expect(toSaved(text, "f", named)).toEqual({ message: 'Não há um cartão chamado "cartão removido (2)" neste painel.' });
  });

  it("keeps an unknown text as text", () => {
    expect(one('=SE(1=1;"<script>";"")')).toMatchObject({ value: { text: "<script>" } });
  });
});

describe("the limits", () => {
  const long = "Fórmula longa demais: o máximo é 1.000 caracteres.";
  const parts = "Fórmula com partes demais. Divida em dois cartões.";
  const repeated = (text: string, count: number, separator = "") => Array(count).fill(text).join(separator);

  // The server has the same test: "=", 30 cards, 29 signs and 940 spaces are 1,000.
  it("1,000 characters, each card counting as one, typed or saved", () => {
    const id = repeated("i", 36);
    const named: Card[] = [{ id, title: repeated("a", 60), source: count(1) }];
    const text = (card: string, spaces: number) => `=${repeated(" ", spaces)}${repeated(card, 30, "+")}`;
    const typedCard = `[${repeated("a", 60)}]`;
    const cards = [...named, formula("f", "=1")];
    expect(toSaved(text(typedCard, 940), "f", cards)).toEqual({ saved: text(`{${id}}`, 940) });
    expect(units(one(text(`{${id}}`, 940), "number", named))).toBe(3_000);
    expect(toSaved(text(typedCard, 941), "f", cards)).toEqual({ message: long });
    expect(message(one(text(`{${id}}`, 941), "number", named))).toBe(long);
  });

  it("20 levels", () => {
    expect(units(one(`=${repeated("(", 20)}1${repeated(")", 20)}`))).toBe(100);
    expect(typed(`=${repeated("(", 21)}1${repeated(")", 21)}`)).toBe(parts);
  });

  it("30 cards in a formula and 30 items in a function", () => {
    expect(units(one(`=${repeated("{n}", 30, "+")}`))).toBe(9_000);
    expect(message(one(`=${repeated("{n}", 31, "+")}`))).toBe(parts);
    expect(units(one(`=SOMA(${repeated("1", 30, ";")})`))).toBe(3_000);
    expect(message(one(`=SOMA(${repeated("1", 31, ";")})`))).toBe("SOMA precisa de 1 a 30 itens.");
  });

  it("30 formulas in a panel", () => {
    const results = [...calculate(Array.from({ length: MAX_FORMULAS + 1 }, (_, index) => formula(`f${index}`, "=1"))).values()];
    expect(results.map(({ state }) => state)).toEqual([...Array(MAX_FORMULAS).fill("ready"), "error"]);
  });

  it("1,000 rows in a list", () => {
    const rows = (length: number): Card[] => [{ id: "l", title: "l", source: expenses(Array.from({ length }, () => ["a", 1, "1", ""])) }];
    expect(units(one("=SOMA({l})", "money", rows(MAX_ROWS)))).toBe(1_000);
    expect(message(one("=SOMA({l})", "money", rows(MAX_ROWS + 1)))).toBe('"l" tem linhas demais para uma fórmula.');
  });

  it("R$ 999.999.999.999,99", () => {
    expect(units(one("=999999999999,99", "money"))).toBe(99_999_999_999_999);
    expect(units(one("=-999999999999,99", "money"))).toBe(-99_999_999_999_999);
    expect(message(one("=999999999999,995", "money"))).toBe("O resultado é grande demais para mostrar.");
  });

  it("60 digits in the middle", () => {
    const [nines, more] = [repeated("9", 60), repeated("9", 61)];
    expect(units(one(`=${nines}/${nines}`))).toBe(100);
    expect(message(one(`=${more}/${more}`))).toBe("Este número é grande demais para uma fórmula.");
    expect(message(one(`=${nines}*${nines}`))).toBe("O resultado é grande demais para mostrar.");
  });

  it("30,000 steps in the panel, and the formulas before that still answer", () => {
    const cards: Card[] = [{ id: "l", title: "l", source: expenses(Array.from({ length: 1_000 }, () => ["a", 1, "1", ""])) }];
    const sums = (count: number) => Array.from({ length: count }, (_, index) => formula(`f${index}`, `=SOMA(${repeated("{l}", 10, ";")})`));
    const states = (count: number) => [...calculate([...cards, ...sums(count)]).values()].map(({ state }) => state);
    expect(MAX_STEPS).toBe(30_000);
    expect(states(2)).toEqual(Array(2).fill("ready"));
    expect(states(3)).toEqual([...Array(2).fill("ready"), "error"]);
  });
});

// The slowest panels that the limits allow, built on purpose. The bar is loose because the CI is a busy machine: what it
// proves is that no panel takes seconds.
describe("the time of the worst panels", () => {
  const thirty = (text: (index: number) => string) => Array.from({ length: MAX_FORMULAS }, (_, index) => formula(`f${index}`, text(index)));
  const rows = Array.from({ length: MAX_ROWS }, (_, index) => [`Categoria ${index}`, 99_999_999_999 - index, "33.3333333333", ""]);
  const full: Card = { id: "l", title: "l", source: expenses(rows) };
  const accented = "ã".repeat(900);
  const wide: Card = { id: "w", title: "w", source: expenses(rows.map(([, ...rest], index) => [`${"Ção".repeat(66)}${index}`, ...rest])) };
  const prime = "1000000000000000000000000000057";
  const panels: Record<string, Card[]> = {
    "long fractions": thirty(() => `=1/${prime}${"+1/7-1/7".repeat(110)}`),
    "long products": thirty(() => `=${prime}/${prime.replace("57", "59")}${`*${prime}/${prime}`.repeat(13)}`),
    "long divisions": thirty(() => `=${prime}${"/7*3/11*13".repeat(90)}`),
    "long percentages": thirty(() => `=1${"%".repeat(990)}`),
    "sums of lists": [full, ...thirty(() => `=SOMA(${Array(30).fill("{l}").join(";")})`)],
    "averages with a long fraction": [full, ...thirty(() => `=MÉDIA(1/${prime};${Array(29).fill("{l}.Parte").join(";")})`)],
    "texts of lists": [full, ...thirty((index) => `=${Array(14).fill(`SOMASE({l}.Categoria;"Categoria ${index}";{l})`).join("+")}`)],
    "long criteria": [full, ...thirty((index) => `=SOMASE({l}.Categoria;"${accented}${index}";{l})`)],
    "long labels": [wide, ...thirty((index) => `=SOMASE({w}.Categoria;"${"Ção".repeat(66)}${index}";{w})`)],
    "smallest of lists": [full, ...thirty(() => `=MÍNIMO(${Array(30).fill("{l}").join(";")})`)],
    "every formula citing the others": thirty((index) => `=${Array.from({ length: index }, (_, other) => `{f${other}}`).join("+") || "1"}`),
    "every formula in a way back": thirty((index) => `=${Array.from({ length: 30 }, (_, other) => `{f${(index + other) % 30}}`).join("+")}`),
    "pasted names": thirty(() => `={${"a".repeat(9_000)}}`),
  };

  it("asks once for the unit of each card, however long the sum", () => {
    let reads = 0;
    class Counted extends Map<string, Card> {
      get(id: string) {
        reads++;
        return super.get(id);
      }
    }
    const cards = new Counted([["n", { id: "n", title: "n", source: count(1) }]]);
    refuseLoosePercent(treeOf(tokensOf(`={n}${"+{n}".repeat(29)}${"+1/7-1/7".repeat(100)}`, "saved")), cards, new Map());
    expect(reads).toBe(30);
  });

  it.each(Object.keys(panels))("%s", (name) => {
    calculate(panels[name]);
    const start = performance.now();
    calculate(panels[name]);
    const spent = performance.now() - start;
    if (process.env.FORMULA_TIMES) process.stdout.write(`${name}: ${spent.toFixed(1)} ms\n`);
    expect(spent).toBeLessThan(1_000);
  });
});

it("always answers, whatever is typed", () => {
  const pieces = ["=", "[Receitas]", "[Por categoria].Valor", "{r}", "SE(", "SOMA(", "SOMASE(", "ARRED(", "(", ")", ";", "+", "-", "*", "/", "%", "<", ">", "0", "1,5", "9".repeat(30), '"a"', '"', "[", " ", "é", "😀", "\n", "."];
  let seed = 7;
  const random = (limit: number) => (seed = (seed * 48_271) % 2_147_483_647) % limit;
  for (let round = 0; round < 5_000; round++) {
    const text = Array.from({ length: random(14) }, () => pieces[random(pieces.length)]).join("");
    const saved = toSaved(text, "f", [...sources, formula("f", "=1")]);
    if ("message" in saved) expect(saved.message).toMatch(/\.$/);
    else expect(["ready", "error"]).toContain(one(saved.saved).state);
  }
});
