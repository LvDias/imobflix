use serde_json::{Value, json};

use crate::answer::{page, pick, rows};
use crate::tool::{Field, PER_PAGE, Tool};

const LIST: &[(&str, &str)] = &[("per_page", PER_PAGE)];
const BOOK: Field = Field::RequiredId("book_id", "Identificador do livro, vindo de list_books.");

pub fn tools() -> Vec<Tool> {
    let read = |name, description, path, fixed, fields, cut| Tool {
        name,
        description,
        permission: "finance:access",
        reads_only: true,
        method: "GET",
        path,
        fixed,
        fields,
        cut,
    };
    vec![
        read(
            "list_books",
            "Livros financeiros da empresa que a pessoa pode ver no chat.",
            "/api/finance/books",
            &[],
            &[],
            books,
        ),
        read(
            "read_period_summary",
            "Resumo de um mês e do ano até o fim dele: receitas, despesas, resultado, saldo e total por categoria. Valores em centavos de real. settled é o realizado; counted soma também o pendente.",
            "/api/finance/books/{book_id}/summary",
            &[],
            &[BOOK, Field::RequiredYear, Field::RequiredMonth],
            summary,
        ),
        read(
            "list_entries",
            "Lançamentos de um livro, com o total do filtro inteiro. Valores em centavos de real, sempre positivos: group diz se entrou ou saiu.",
            "/api/finance/books/{book_id}/entries",
            LIST,
            &[
                BOOK,
                Field::Year,
                Field::Month,
                Field::Choice(
                    "group",
                    &[
                        "income",
                        "expense",
                        "investment",
                        "redemption",
                        "contribution",
                        "withdrawal",
                    ],
                    "Só lançamentos deste grupo.",
                ),
                Field::Choice(
                    "status",
                    &["settled", "pending", "cancelled", "counted"],
                    "settled: realizados; pending: pendentes; counted: os dois.",
                ),
                Field::Id(
                    "category",
                    "Identificador da categoria, vindo de read_period_summary.",
                ),
                Field::Text("text", "Parte da descrição."),
                Field::Page,
            ],
            entries,
        ),
        read(
            "list_charge_notices",
            "Avisos de hoje: contas fixas a vencer ou atrasadas. Valores em centavos de real.",
            "/api/finance/charge-notices",
            LIST,
            &[Field::Page],
            charge_notices,
        ),
        read(
            "read_budgets",
            "Comparação do gasto do mês com as metas por categoria. Valores em centavos de real.",
            "/api/finance/books/{book_id}/budgets",
            &[],
            &[BOOK, Field::RequiredYear, Field::RequiredMonth],
            budgets,
        ),
        read(
            "read_monthly_totals",
            "Totais de cada mês de um ano e do ano inteiro. Valores em centavos de real.",
            "/api/finance/books/{book_id}/cash-flow",
            &[],
            &[BOOK, Field::RequiredYear],
            monthly_totals,
        ),
    ]
}

fn books(body: &Value) -> Value {
    json!({ "books": rows(body, |book| pick(book, &["id", "name"])), "link": "/financeiro" })
}

fn opening_balance(balance: &Value) -> Value {
    Value::Object(pick(balance, &["amount", "source", "year"]))
}

fn summary(body: &Value) -> Value {
    let summary = &body["data"];
    let period = |name: &str| {
        let categories = json!({ "data": summary[name]["categories"] });
        json!({
            "statement": summary[name]["statement"],
            "categories": rows(&categories, |category| {
                pick(category, &["category_id", "name", "group", "totals"])
            }),
        })
    };
    json!({
        "has_entries": summary["has_entries"],
        "month": period("month"),
        "year": period("year"),
        "opening_balance": opening_balance(&summary["opening_balance"]),
        "link": "/financeiro",
    })
}

fn entries(body: &Value) -> Value {
    let mut listed = page(body);
    listed["totals"] = body["totals"].clone();
    listed["entries"] = rows(body, |entry| {
        let mut cut = pick(
            entry,
            &[
                "date",
                "description",
                "amount",
                "group",
                "status",
                "payment_method",
                "installment",
                "note",
            ],
        );
        for field in ["category", "subcategory", "account", "card"] {
            if let Some(name) = entry[field].get("name") {
                cut.insert(field.into(), name.clone());
            }
        }
        cut
    });
    listed["link"] = json!("/financeiro/lancamentos");
    listed
}

fn charge_notices(body: &Value) -> Value {
    let mut listed = page(body);
    listed["notices"] = rows(body, |notice| {
        let charge = &notice["charge"];
        let mut cut = pick(
            charge,
            &[
                "name",
                "amount",
                "frequency",
                "next_due_date",
                "status",
                "late_count",
                "late_total",
                "payment_method",
            ],
        );
        cut.insert("book".into(), notice["book"]["name"].clone());
        cut.insert("category".into(), charge["category"]["name"].clone());
        if let Some(name) = charge["responsible"].get("name") {
            cut.insert("responsible".into(), name.clone());
        }
        cut
    });
    listed["link"] = json!("/financeiro/avisos");
    listed
}

fn budgets(body: &Value) -> Value {
    let month = &body["data"];
    let list = |name: &str| json!({ "data": month[name] });
    json!({
        "amount": month["amount"],
        "counted": month["counted"],
        "budgets": rows(&list("budgets"), |row| {
            let mut cut = pick(row, &["amount", "remaining", "percentage", "status"]);
            cut.extend(pick(&row["spending"], &["name", "counted", "settled"]));
            cut
        }),
        "without_budget": rows(&list("without_budget"), |row| {
            pick(row, &["name", "counted", "settled"])
        }),
        "link": "/financeiro/metas",
    })
}

fn monthly_totals(body: &Value) -> Value {
    let year = json!({ "data": body["data"]["months"] });
    json!({
        "months": rows(&year, |month| pick(month, &["month", "statement"])),
        "year": body["data"]["year"],
        "opening_balance": opening_balance(&body["data"]["opening_balance"]),
        "link": "/financeiro/fluxo-de-caixa",
    })
}
