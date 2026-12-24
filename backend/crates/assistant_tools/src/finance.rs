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
            "Lançamentos de um livro. total conta todos os do filtro, inclusive cancelados; totals soma só realizados e pendentes. Para filtrar por mês, informe também o ano. Valores em centavos de real, sempre positivos: group diz se entrou ou saiu. Transferência com outro livro mostra só o lado deste, sem a descrição.",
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
                    "settled: realizados; pending: pendentes; counted: os dois; cancelled: cancelados, que não entram em nenhuma soma.",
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
    let books = rows(body, |book| {
        let mut cut = pick(book, &["id", "name"]);
        let id = book["id"].as_str().unwrap_or_default();
        cut.insert("link".into(), json!(format!("/financeiro?livro={id}")));
        cut
    });
    json!({ "books": books })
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
        cut.insert("book_id".into(), notice["book"]["id"].clone());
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

#[cfg(test)]
mod tests {
    use super::*;

    const BOOK_ID: &str = "019b0000-0000-7000-8000-000000000001";

    fn tool(name: &str) -> Tool {
        tools().into_iter().find(|tool| tool.name == name).unwrap()
    }

    #[test]
    fn the_link_opens_the_same_book_and_period() {
        for (name, period, link) in [
            (
                "read_period_summary",
                json!({ "year": 2026, "month": 1 }),
                "/financeiro?livro=ID&ano=2026&mes=1",
            ),
            (
                "list_entries",
                json!({ "year": 2026 }),
                "/financeiro/lancamentos?livro=ID&ano=2026&mes=todos",
            ),
            (
                "list_entries",
                json!({}),
                "/financeiro/lancamentos?livro=ID",
            ),
            (
                "list_entries",
                json!({
                    "year": 2026, "month": 1, "group": "expense", "status": "counted",
                    "category": BOOK_ID, "text": "Água & luz",
                }),
                "/financeiro/lancamentos?livro=ID&ano=2026&mes=1&grupo=gasto&situacao=contados&categoria=ID&busca=%C3%81gua%20%26%20luz",
            ),
            (
                "read_budgets",
                json!({ "year": 2026, "month": 12 }),
                "/financeiro/metas?livro=ID&ano=2026&mes=12",
            ),
            (
                "read_monthly_totals",
                json!({ "year": 2026 }),
                "/financeiro/fluxo-de-caixa?livro=ID&ano=2026&mes=todos",
            ),
        ] {
            let mut input = period;
            input["book_id"] = json!(BOOK_ID);
            let answer = tool(name).answer(&input, &json!({}));
            assert_eq!(answer["link"], json!(link.replace("ID", BOOK_ID)), "{name}");
        }
    }

    #[test]
    fn a_notice_tells_which_book_was_read() {
        let notice = json!({ "book": { "id": BOOK_ID, "name": "Empresa" }, "charge": {} });
        let notices = tool("list_charge_notices");
        let answer = notices.answer(&json!({}), &json!({ "data": [notice] }));
        let ids = notices.record_ids(&json!({}), &answer);
        assert_eq!(ids.books, [BOOK_ID.parse().unwrap()].into());
        assert!(notices.is_finance());
    }

    #[test]
    fn a_period_that_is_missing_or_out_of_range_is_refused() {
        let summary = tool("read_period_summary");
        let request = |year: Value, month: Value| {
            summary
                .request(&json!({ "book_id": BOOK_ID, "year": year, "month": month }))
                .is_ok()
        };
        assert!(request(json!(2026), json!(12)));
        for (year, month) in [
            (Value::Null, json!(1)),
            (json!(2026), Value::Null),
            (json!(1899), json!(1)),
            (json!(2200), json!(1)),
            (json!(2026), json!(0)),
            (json!(2026), json!(13)),
            (json!("2026"), json!(1)),
        ] {
            assert!(!request(year.clone(), month.clone()), "{year} {month}");
        }
        assert!(tool("list_entries").request(&json!({})).is_err());
    }
}
