# Phase 3 — the fictional year

Invented data for 2025, with the results Phase 3 must reproduce to the cent (criterion 92 of `../phase-3.md`). `entries.csv` has the 135 entries (PJ 77, PF 58). The expected values below were computed outside the system: the monthly figures by two independent routes (a script and a SQL query) that agree, the loan and the debt plans by a script that follows the rules word for word. A difference is a bug in the system or here; nobody adjusts this file to match the code without the PO.

`python3 docs/product/phase-3-year/year.py` recomputes every table here, and the redemption tables of criterion 95, from `entries.csv` and the rules; it uses no code of the system. `measure.py`, in the same folder, measures criterion 91 (p95 with 20.000 entries) against a running `make e2e-stack-up`.

Measured on 2026-12-23 with the production build on Compose (Apple M4, 10 cores, Docker with 4), 3 rounds of 100 calls each, machine load from 32 down to 22. Worst p95 of the rounds: summary 280 ms, cash flow 241 ms, list 307 ms (last page 199 ms, text search 251 ms). Limit: 500 ms.

Reference date ("today"): **2026-01-15**. Money in the tables is in reais; the CSV is in cents. In the CSV, `status` is `settled` (Efetivado), `pending` (Aguardando) or `cancelled` (Cancelado), and entries with the same `link` were created together by one action (`transfer-*`, `owner-paid-*`, `installments-*`).

Opening balance of 2025: PJ 2.500,00; PF -350,00.

## Rules 1 to 6: every entry that is not cancelled

PJ

| Month | Receitas | Gastos | Investimentos | Aportes | Retiradas | Resultado | Saldo do mês | Acumulado |
|---|---|---|---|---|---|---|---|---|
| 01 | 12.450,00 | 7.097,00 | 0,00 | 0,00 | 3.500,00 | 5.353,00 | 1.853,00 | 4.353,00 |
| 02 | 9.876,54 | 6.693,09 | 0,00 | 0,00 | 0,00 | 3.183,45 | 3.183,45 | 7.536,45 |
| 03 | 6.450,33 | 6.824,72 | 0,00 | 187,45 | 0,00 | -374,39 | -186,94 | 7.349,51 |
| 04 | 15.300,75 | 7.368,05 | 0,00 | 0,00 | 5.000,00 | 7.932,70 | 2.932,70 | 10.282,21 |
| 05 | 1.500,00 | 6.040,00 | 0,00 | 7.000,00 | 0,00 | -4.540,00 | 2.460,00 | 12.742,21 |
| 06 | 11.200,99 | 6.822,05 | 3.000,00 | 0,00 | 0,00 | 4.378,94 | 1.378,94 | 14.121,15 |
| 07 | 7.125,40 | 6.828,27 | 0,00 | 0,00 | 0,00 | 297,13 | 297,13 | 14.418,28 |
| 08 | 9.300,00 | 7.108,00 | 0,00 | 0,00 | 0,00 | 2.192,00 | 2.192,00 | 16.610,28 |
| 09 | 14.150,10 | 7.179,34 | 2.000,00 | 0,00 | 4.250,50 | 6.970,76 | 720,26 | 17.330,54 |
| 10 | 3.333,34 | 6.581,80 | 0,00 | 231,80 | 0,00 | -3.248,46 | -3.016,66 | 14.313,88 |
| 11 | 3.333,33 | 7.985,00 | 0,00 | 0,00 | 0,00 | -4.651,67 | -4.651,67 | 9.662,21 |
| 12 | 22.083,58 | 8.437,17 | 0,00 | 0,00 | 6.000,00 | 13.646,41 | 7.646,41 | 17.308,62 |
| Year | 116.104,36 | 84.964,49 | 5.000,00 | 7.419,25 | 18.750,50 | 31.139,87 | 14.808,62 | 17.308,62 |

PF

| Month | Receitas | Gastos | Investimentos | Aportes | Retiradas | Resultado | Saldo do mês | Acumulado |
|---|---|---|---|---|---|---|---|---|
| 01 | 8.000,00 | 3.660,23 | 0,00 | 0,00 | 0,00 | 4.339,77 | 4.339,77 | 3.989,77 |
| 02 | 4.500,00 | 3.417,70 | 600,00 | 0,00 | 0,00 | 1.082,30 | 482,30 | 4.472,07 |
| 03 | 4.500,00 | 3.324,15 | 0,00 | 0,00 | 0,00 | 1.175,85 | 1.175,85 | 5.647,92 |
| 04 | 9.500,00 | 3.780,90 | 0,00 | 0,00 | 0,00 | 5.719,10 | 5.719,10 | 11.367,02 |
| 05 | 4.500,00 | 10.283,77 | 600,00 | 0,00 | 0,00 | -5.783,77 | -6.383,77 | 4.983,25 |
| 06 | 5.399,90 | 3.992,09 | 0,00 | 0,00 | 0,00 | 1.407,81 | 1.407,81 | 6.391,06 |
| 07 | 4.500,00 | 4.002,20 | 0,00 | 0,00 | 0,00 | 497,80 | 497,80 | 6.888,86 |
| 08 | 4.500,00 | 3.370,60 | 1.050,00 | 0,00 | 0,00 | 1.129,40 | 79,40 | 6.968,26 |
| 09 | 8.750,50 | 3.338,11 | 0,00 | 0,00 | 0,00 | 5.412,39 | 5.412,39 | 12.380,65 |
| 10 | 4.500,00 | 3.957,09 | 0,00 | 0,00 | 0,00 | 542,91 | 542,91 | 12.923,56 |
| 11 | 4.500,00 | 3.900,49 | 600,00 | 0,00 | 0,00 | 599,51 | -0,49 | 12.923,07 |
| 12 | 10.500,00 | 4.440,54 | 1.000,00 | 0,00 | 0,00 | 6.059,46 | 5.059,46 | 17.982,53 |
| Year | 73.650,40 | 51.467,87 | 3.850,00 | 0,00 | 0,00 | 22.182,53 | 18.332,53 | 17.982,53 |

The accumulated of December is the opening balance of 2026 when none is typed: PJ 17.308,62, PF 17.982,53.

## The settled part

Months not listed equal the tables above.

| Book | Month | Receitas | Gastos | Investimentos | Aportes | Retiradas | Resultado | Saldo do mês | Acumulado |
|---|---|---|---|---|---|---|---|---|---|
| PJ | 11 | 3.333,33 | 7.260,00 | 0,00 | 0,00 | 0,00 | -3.926,67 | -3.926,67 | 10.387,21 |
| PJ | 12 | 18.750,25 | 6.275,02 | 0,00 | 0,00 | 6.000,00 | 12.475,23 | 6.475,23 | 16.862,44 |
| PJ | Year | 112.771,03 | 82.077,34 | 5.000,00 | 7.419,25 | 18.750,50 | 30.693,69 | 14.362,44 | 16.862,44 |
| PF | 11 | 4.500,00 | 3.500,50 | 600,00 | 0,00 | 0,00 | 999,50 | 399,50 | 13.323,06 |
| PF | 12 | 10.500,00 | 3.930,34 | 0,00 | 0,00 | 0,00 | 6.569,66 | 6.569,66 | 19.892,72 |
| PF | Year | 73.650,40 | 50.557,68 | 2.850,00 | 0,00 | 0,00 | 23.092,72 | 20.242,72 | 19.892,72 |

## By category, year, not cancelled

| Book | Group | Category | Total |
|---|---|---|---|
| PJ | Aporte | Aportes dos sócios | 7.419,25 |
| PJ | Gasto | Administrativo | 8.031,80 |
| PJ | Gasto | Ferramentas e infraestrutura | 389,90 |
| PJ | Gasto | Governo | 6.766,27 |
| PJ | Gasto | Logística | 187,45 |
| PJ | Gasto | Marketing | 14.451,92 |
| PJ | Gasto | Pessoas | 54.000,00 |
| PJ | Gasto | Produção | 1.137,15 |
| PJ | Receita | Patrocínios e parcerias | 1.500,00 |
| PJ | Receita | Vendas diretas | 101.028,63 |
| PJ | Receita | Vendas por parceiros | 13.575,73 |
| PJ | Investimento | Baixo risco | 3.000,00 |
| PJ | Investimento | Médio risco | 2.000,00 |
| PJ | Retirada | Retiradas dos sócios | 18.750,50 |
| PF | Gasto | Amortização | 15.000,00 |
| PF | Gasto | Empresa | 7.231,80 |
| PF | Gasto | Essencial | 26.097,33 |
| PF | Gasto | Segurança | 742,10 |
| PF | Gasto | Supérfluo | 2.396,64 |
| PF | Receita | Outras receitas | 18.750,50 |
| PF | Receita | Outras vendas | 899,90 |
| PF | Receita | Trabalho | 54.000,00 |
| PF | Investimento | Alto risco | 450,00 |
| PF | Investimento | Baixo risco | 3.400,00 |

## Rule 7: cards

| Card | Limit | Closing day | Due day |
|---|---|---|---|
| Cartão PJ | 10.000,00 | 25 | 5 |
| Cartão PF | 3.000,00 | 31 | 10 |

| Card | Invoice (month it is due) | Entries | Total | State |
|---|---|---|---|---|
| Cartão PJ | 12/2025 | Anúncios 12/11, Assinatura do CRM 25/11 (on the closing day) | 1.910,00 | Paga |
| Cartão PJ | 01/2026 | Fotos do imóvel 26/11, Anúncios 12/12 | 2.475,00 | Atrasada |
| Cartão PJ | 02/2026 | Impressão de placas 26/12 | 412,15 | Aberta |
| Cartão PF | 12/2025 | Lazer 30/11 (closes on day 30) | 399,99 | Atrasada |
| Cartão PF | 01/2026 | Lazer 31/12 | 510,20 | Atrasada |

Cartão PJ: used 2.887,15, available 7.112,85. Cartão PF: used 910,19, available 2.089,81. The cancelled course counts nowhere.

Paying the 01/2026 invoice of Cartão PJ: used becomes 412,15; the "not cancelled" tables do not change by one cent; no entry is created.

## Rule 8: budgets

Marketing (PJ) 1.250,00 per month and Administrativo (PJ) 650,00 per month, both from January 2025. Essencial (PF) 2.500,00 per month from January 2025 and 2.600,00 from December 2025.

| Category | Month | Spent | Percentage shown | State |
|---|---|---|---|---|
| Marketing | 06/2025 | 999,99 | 79,9% | Dentro da meta |
| Marketing | 10/2025 | 1.000,00 | 80,0% | Atenção |
| Marketing | 01/2025 | 1.200,00 | 96,0% | Atenção |
| Marketing | 07/2025 | 1.250,75 | 100,0% | Estourou, by 0,75 |
| Marketing | 08/2025 | 1.400,00 | 112,0% | Estourou, by 150,00 |
| Administrativo | 01/2025 | 650,00 | 100,0% | Atenção |
| Administrativo | 10/2025 | 881,80 | 135,6% | Estourou, by 231,80 |
| Essencial | 11/2025 | 2.250,50 | 90,0% | Atenção |
| Essencial | 12/2025 | 2.680,34 | 103,0% | Estourou, by 80,34 |

## Rule 9: reserve, 6 months

| Book | Expenses of the 12 months | Monthly average shown | Goal | Current reserve | Percentage shown |
|---|---|---|---|---|---|
| PJ | 84.964,49 | 7.080,37 | 42.482,25 | 3.000,00 | 7,0% |
| PF | 51.467,87 | 4.288,99 | 25.733,94 | 2.400,00 | 9,3% |

The goal comes from the year total, not from the rounded average (which would give 42.482,22 in PJ). The PF reserve leaves out the pending 1.000,00 and Alto risco.

## Rule 10: loans, PF

| Loan | Installment | Remaining | Monthly rate | Outstanding |
|---|---|---|---|---|
| Carro | 1.250,00 | 18 | 1,5% | 19.590,70 |
| Família | 400,00 | 10 | none | 4.000,00 |

With an 18 × 1.250,00 loan at a rate of 0%, the answer is 22.500,00, the same as without a rate.

## Rule 11: card debts, PF

| Debt | Balance | Monthly rate | Monthly payment |
|---|---|---|---|
| A | 3.200,00 | 12,5% | 600,00 |
| B | 1.800,00 | 9,9% | 300,00 |
| C | 950,00 | 12,5% | 200,00 |

Order: C, A, B (C and A tie on the rate, and C owes less).

| Extra per month | Term | Settled in month | Interest C | Interest A | Interest B | Total interest | Saved |
|---|---|---|---|---|---|---|---|
| 0,00 | 10 months | C 8, A 9, B 10 | 582,22 | 2.373,14 | 1.058,73 | 4.014,09 | 0,00 |
| 250,00 | 7 months | C 3, A 6, B 7 | 226,85 | 1.707,18 | 926,63 | 2.860,66 | 1.153,43 and 3 months |

Balances without extra after month 1: C 868,75, A 3.000,00, B 1.678,20. After month 2: C 777,34, A 2.775,00, B 1.544,34.

A separate debt of 1.000,00 at 15% paying 150,00 a month is never paid off ("não quita"). With 50,00 extra it ends in 10 months, with 984,83 of interest.

## Rule 12: net worth on 2026-01-15

| Book | Assets | Settled investments | Loans | Card debts | Net worth |
|---|---|---|---|---|---|
| PJ | 12.000,00 | 5.000,00 | 0,00 | 0,00 | 17.000,00 |
| PF | 478.500,00 (420.000,00 + 58.500,00) | 2.850,00 | 23.590,70 | 5.950,00 | 451.809,30 |

## Recurring charges on 2026-01-15

| Charge | Frequency | Notice day | Due day | Amount | Paid until | Next due | Next notice | Late installments | Late total | State |
|---|---|---|---|---|---|---|---|---|---|---|
| Aluguel da sala | monthly | 5 | 10 | 1.500,00 | 10/11/2025 | 10/12/2025 | 05/12/2025 | 2 | 3.000,00 | Atrasado |
| Internet | monthly | 15 | 20 | 129,90 | 20/12/2025 | 20/01/2026 | 15/01/2026 | 0 | 0,00 | Avisar |
| Software | monthly | 28 | 3 | 79,00 | 03/01/2026 | 03/02/2026 | 28/01/2026 | 0 | 0,00 | Em dia |
| Alvará | yearly, January | 10 | 15 | 640,00 | 15/01/2025 | 15/01/2026 | 10/01/2026 | 0 | 0,00 | Avisar (due today) |
| Associação (deactivated) | monthly | 25 | 31 | 89,90 | 30/09/2025 | 31/10/2025 | 25/10/2025 | 3 | 269,70 | Atrasado |
| Telefone (ended on 20/11/2025) | monthly | 5 | 10 | 200,00 | 10/08/2025 | none | none | 3 at the end | 600,00 at the end | Encerrada |

Late total of the active ones: 3.000,00. Of the deactivated ones, shown apart: 269,70. Telefone enters neither.

## Reconciliation, 2025

| | Total in PJ | Paired with PF | Without a pair |
|---|---|---|---|
| Retiradas | 18.750,50 | 12.750,50 | 6.000,00 |
| Aportes | 7.419,25 | 7.231,80 | 187,45 |

For the 6.000,00 of 18/12 (`PJ-074`), the only suggestion is the PF income of 20/12 (`PF-056`). Pairing them changes no total of either book.
