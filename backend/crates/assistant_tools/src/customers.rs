use serde_json::{Map, Value, json};

use crate::answer::{keeping, names, not_in_the_chat, page, pick, rows};
use crate::tool::{Field, PER_PAGE, Tool};

const LIST: &[(&str, &str)] = &[("per_page", PER_PAGE)];
const CONTACT: &str = "Identificador do cliente, vindo de outra ferramenta.";
const CHANGES: [&str; 11] = [
    "deal_created",
    "stage_changed",
    "value_changed",
    "assignee_added",
    "assignee_removed",
    "party_added",
    "party_removed",
    "party_role_changed",
    "deal_closed",
    "deal_lost",
    "deal_reopened",
];
const LEADS: usize = 5;
const DEAL: &str = "Identificador do negócio, vindo de outra ferramenta.";

pub fn tools() -> Vec<Tool> {
    let read = |name, description, path, fixed, fields, cut| Tool {
        name,
        description,
        permission: "customer:read",
        reads_only: true,
        method: "GET",
        path,
        fixed,
        fields,
        cut,
    };
    vec![
        read(
            "search_contacts",
            "Procura clientes por nome, e-mail ou WhatsApp. Não procura por CPF, CNPJ, RG nem dado bancário.",
            "/api/contacts",
            LIST,
            &[
                Field::Text("text", "Parte do nome, do e-mail ou do WhatsApp."),
                Field::Choice(
                    "profile",
                    &["buyer", "seller", "investor"],
                    "Só clientes com este perfil.",
                ),
                Field::Page,
            ],
            contacts,
        ),
        read(
            "read_contact",
            "Abre a ficha de um cliente. CPF, CNPJ e RG vêm mascarados.",
            "/api/contacts/{id}",
            &[],
            &[Field::RequiredId("id", CONTACT)],
            contact,
        ),
        read(
            "read_contact_timeline",
            "Linha do tempo de um cliente: conversas, visitas, propostas, anotações e mudanças, da mais recente para a mais antiga. Algumas mudanças não aparecem no chat, então o total pode ser maior que o mostrado.",
            "/api/contacts/{id}/timeline",
            LIST,
            &[Field::RequiredId("id", CONTACT), Field::Page],
            timeline,
        ),
        read(
            "list_follow_ups",
            "Follow-ups em aberto, do mais antigo para o mais novo. Os que estão sem responsável não aparecem no chat, então uma página pode vir com menos de 20 itens.",
            "/api/follow-ups",
            LIST,
            &[
                Field::Choice(
                    "when",
                    &["late", "today", "until_today", "next"],
                    "late: atrasados, só de dias anteriores; today: o dia de hoje inteiro, também o que já passou da hora; until_today: atrasados e de hoje; next: próximos.",
                ),
                Field::Choice(
                    "assignee",
                    &["me"],
                    "me: só os da pessoa que pergunta. Sem este campo, os de todos que ela pode ver.",
                ),
                Field::Id("contact_id", CONTACT),
                Field::Id("deal_id", DEAL),
                Field::Page,
            ],
            follow_ups,
        ),
        read(
            "list_stages",
            "Etapas do funil, na ordem, com o identificador que list_deals usa. funnel rent: do funil de locação.",
            "/api/stages",
            &[],
            &[],
            stages,
        ),
        read(
            "list_deals",
            "Negócios do funil. Valores em centavos de real; com funnel rent, é o aluguel por mês. O total considera os filtros usados.",
            "/api/deals",
            LIST,
            &[
                Field::Text("customer", "Parte do nome do cliente."),
                Field::Text("property", "Parte do nome do imóvel."),
                Field::Id("contact_id", CONTACT),
                Field::Id("stage_id", "Identificador da etapa, vindo de list_stages."),
                Field::Choice("assignee", &["me"], "me: só os da pessoa que pergunta."),
                Field::Flag("stopped", "true: só os parados há dias demais."),
                Field::Choice(
                    "sort",
                    &[
                        "last_change",
                        "highest_value",
                        "lowest_value",
                        "due_date",
                        "longest_stopped",
                    ],
                    "Ordem da lista.",
                ),
                Field::Page,
            ],
            deals,
        ),
        read(
            "read_deal",
            "Abre um negócio. Valores em centavos de real. A comissão não aparece no chat. leads traz só os 5 contatos mais recentes do formulário; leads_total diz quantos há.",
            "/api/deals/{id}",
            &[],
            &[Field::RequiredId("id", DEAL)],
            deal,
        ),
    ]
}

fn link(screen: &str, record: &Value) -> Value {
    json!(format!(
        "/{screen}/{}",
        record["id"].as_str().unwrap_or_default()
    ))
}

fn contacts(body: &Value) -> Value {
    let mut listed = page(body);
    listed["contacts"] = rows(body, |contact| {
        let mut cut = pick(
            contact,
            &[
                "id",
                "name",
                "contact_type",
                "email",
                "whatsapp",
                "profiles",
                "first_contact_on",
            ],
        );
        cut.insert("labels".into(), names(&contact["labels"]));
        cut.insert("link".into(), link("clientes", contact));
        cut
    });
    listed["link"] = json!("/clientes");
    listed
}

fn contact(body: &Value) -> Value {
    let contact = &body["data"];
    let mut cut = pick(
        contact,
        &[
            "id",
            "name",
            "contact_type",
            "email",
            "whatsapp",
            "birth_date",
            "age",
            "marital_status",
            "profession",
            "street",
            "number",
            "complement",
            "district",
            "city",
            "state",
            "zip_code",
            "profiles",
            "source",
            "first_contact_on",
            "notes",
            "anonymized_on",
        ],
    );
    let link = link("clientes", contact);
    let masked = |field: &str| match &contact[field] {
        Value::Null => Value::Null,
        document => Value::Object(pick(document, &["type", "ending"])),
    };
    cut.insert("masked_document".into(), masked("document"));
    cut.insert("masked_rg".into(), masked("rg"));
    cut.insert("labels".into(), names(&contact["labels"]));
    cut.insert(
        "files".into(),
        not_in_the_chat(&format!("{}#arquivos", link.as_str().unwrap_or_default())),
    );
    cut.insert("link".into(), link);
    json!({ "contact": cut })
}

fn timeline(body: &Value) -> Value {
    let mut listed = page(body);
    let known = keeping(body, |entry| {
        let change = &entry["change"];
        change.is_null() || CHANGES.iter().any(|kind| change["kind"] == *kind)
    });
    listed["timeline"] = rows(&known, |entry| {
        let mut cut = pick(
            entry,
            &[
                "occurred_at",
                "author",
                "type",
                "kind",
                "text",
                "amount_cents",
                "form_name",
            ],
        );
        if !entry["change"].is_null() {
            let fields = ["kind", "from", "to", "name", "role", "reason", "text"];
            let change = pick(&entry["change"], &fields);
            cut.insert("change".into(), Value::Object(change));
        }
        insert_deal(&mut cut, &entry["deal"]);
        cut
    });
    listed
}

fn insert_deal(cut: &mut Map<String, Value>, deal: &Value) {
    if !deal.is_null() {
        let deal = pick(deal, &["id", "property_title"]);
        cut.insert("deal".into(), Value::Object(deal));
    }
}

fn follow_ups(body: &Value) -> Value {
    let mut listed = page(body);
    if let Some(listed) = listed.as_object_mut() {
        listed.remove("total");
    }
    let assigned = keeping(body, |follow_up| !follow_up["assignee"].is_null());
    listed["follow_ups"] = rows(&assigned, |follow_up| {
        let mut cut = pick(follow_up, &["action", "due_on", "due_time"]);
        cut.insert("assignee".into(), follow_up["assignee"]["name"].clone());
        let contact = pick(&follow_up["contact"], &["id", "name"]);
        cut.insert("contact".into(), Value::Object(contact));
        insert_deal(&mut cut, &follow_up["deal"]);
        cut
    });
    listed["link"] = json!("/agenda?ver=follow-ups");
    listed["without_assignee"] =
        not_in_the_chat("/agenda?ver=follow-ups&responsavel=sem-responsavel");
    listed
}

fn stages(body: &Value) -> Value {
    json!({ "stages": rows(body, |stage| pick(stage, &["id", "name", "kind", "funnel"])) })
}

fn deals(body: &Value) -> Value {
    let mut listed = page(body);
    listed["deals"] = rows(body, |deal| {
        let mut cut = pick(
            deal,
            &[
                "id",
                "property_title",
                "stage_id",
                "funnel",
                "value_cents",
                "due_on",
                "is_late",
                "stopped_days",
                "closed_on",
                "loss_reason",
                "updated_at",
            ],
        );
        let customer = pick(&deal["customer"], &["contact_id", "name"]);
        cut.insert("customer".into(), Value::Object(customer));
        cut.insert("assignees".into(), names(&deal["assignees"]));
        cut.insert("labels".into(), names(&deal["labels"]));
        cut.insert("link".into(), link("negocios", deal));
        cut
    });
    listed["link"] = json!("/negocios");
    listed
}

fn deal(body: &Value) -> Value {
    let deal = &body["data"];
    let mut cut = pick(
        deal,
        &[
            "id",
            "property_title",
            "property_type",
            "property_use",
            "development",
            "floor_plan",
            "description",
            "stage_id",
            "funnel",
            "value_cents",
            "due_on",
            "is_late",
            "stopped_days",
            "closed_on",
            "days_to_close",
            "loss_reason",
            "created_at",
            "updated_at",
        ],
    );
    let link = link("negocios", deal);
    let list = |field: &str, limit: usize, keys: &[&str]| {
        let found = deal[field].as_array().into_iter().flatten();
        found
            .take(limit)
            .map(|row| Value::Object(pick(row, keys)))
            .collect::<Value>()
    };
    cut.insert(
        "parties".into(),
        list(
            "parties",
            usize::MAX,
            &["contact_id", "name", "role", "is_main", "whatsapp"],
        ),
    );
    cut.insert(
        "leads".into(),
        list(
            "leads",
            LEADS,
            &[
                "contact_id",
                "intent",
                "source",
                "message",
                "property_of_interest",
                "down_payment_cents",
                "desired_installment_cents",
                "received_at",
            ],
        ),
    );
    let leads_total = deal["leads"].as_array().map_or(0, Vec::len);
    cut.insert("leads_total".into(), json!(leads_total));
    cut.insert("assignees".into(), names(&deal["assignees"]));
    cut.insert("labels".into(), names(&deal["labels"]));
    cut.insert(
        "commission".into(),
        not_in_the_chat(link.as_str().unwrap_or_default()),
    );
    cut.insert("link".into(), link);
    json!({ "deal": cut })
}

#[cfg(test)]
mod tests {
    use shared_kernel::UseCaseError;

    use super::*;

    const SEE_THE_SCREEN: &str = "Isto não aparece no chat. Veja na tela.";

    fn tool(name: &str) -> Tool {
        tools().into_iter().find(|tool| tool.name == name).unwrap()
    }

    #[test]
    fn the_files_of_a_customer_are_never_counted() {
        let notice = json!({ "notice": SEE_THE_SCREEN, "link": "/clientes/c1#arquivos" });
        for extra in [
            json!({}),
            json!({ "documents": 3 }),
            json!({ "documents": 0 }),
        ] {
            let mut data = json!({ "id": "c1", "name": "Cliente Inventado" });
            data.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let answer = tool("read_contact").answer(&Value::Null, &json!({ "data": data }));
            assert_eq!(answer["contact"]["files"], notice);
            assert!(answer["contact"].get("documents").is_none());
        }
    }

    #[test]
    fn the_commission_of_a_deal_never_appears() {
        let notice = json!({ "notice": SEE_THE_SCREEN, "link": "/negocios/d1" });
        for fee in [
            Value::Null,
            json!({ "amount_cents": 777_000, "percentage": "6.00", "typed": "percentage" }),
        ] {
            let missing = json!({ "deal": ["fee"], "contacts": [] });
            let body = json!({ "data": { "id": "d1", "fee": fee, "missing": missing } });
            let answer = tool("read_deal").answer(&Value::Null, &body);
            assert_eq!(answer["deal"]["commission"], notice);
            let text = answer.to_string();
            assert!(!text.contains("fee") && !text.contains("777000"), "{text}");
        }
    }

    #[test]
    fn follow_ups_without_an_assignee_are_never_shown_nor_counted() {
        let mine = json!({ "id": "f1", "action": "Ligar", "assignee": { "id": "m", "name": "Ana" },
            "contact": { "id": "c1", "name": "Cliente Inventado", "whatsapp": "+5562900000001" },
            "deal": null, "due_on": "2026-01-10",
            "visit": { "property_id": "p1", "property_code": "IM-0001", "note": "Chave na portaria" } });
        let nobodys = json!({ "id": "f2", "action": "Visitar", "assignee": null,
            "contact": { "id": "c2", "name": "Outro Cliente" }, "deal": null, "due_on": "2026-01-10" });
        let answer = |data: Vec<&Value>| {
            let meta = json!({ "page": 1, "per_page": 20, "total": data.len() });
            tool("list_follow_ups").answer(&Value::Null, &json!({ "data": data, "meta": meta }))
        };
        let with = answer(vec![&mine, &nobodys]);
        assert_eq!(with, answer(vec![&mine]));
        assert_eq!(with["follow_ups"].as_array().unwrap().len(), 1);
        for hidden in ["62900000001", "portaria"] {
            assert!(!with.to_string().contains(hidden), "{with}");
        }
        assert!(with.get("total").is_none());
        let link = "/agenda?ver=follow-ups&responsavel=sem-responsavel";
        let notice = json!({ "notice": SEE_THE_SCREEN, "link": link });
        assert_eq!(with["without_assignee"], notice);
        assert_eq!(answer(vec![])["without_assignee"], notice);
    }

    #[test]
    fn a_deal_does_not_show_a_next_action_that_may_be_nobodys() {
        let next = json!({ "id": "f1", "action": "Visitar", "due_on": "2026-01-10" });
        let deal = json!({ "id": "d1", "next_action": next });
        let answer = tool("list_deals").answer(&Value::Null, &json!({ "data": [deal] }));
        assert_eq!(answer["deals"][0]["id"], "d1");
        assert!(!answer.to_string().contains("Visitar"));
    }

    #[test]
    fn a_change_shows_only_the_kinds_and_fields_that_are_named() {
        let entry = |change: Value| json!({ "type": "history", "author": "Ana", "change": change });
        let lost = json!({ "kind": "deal_lost", "reason": "price", "text": "Caro", "invented": 1 });
        let edited = json!({ "kind": "deal_edited", "fields": ["fee"] });
        let body = json!({ "data": [entry(lost), entry(edited)] });
        let answer = tool("read_contact_timeline").answer(&Value::Null, &body);
        let shown = json!({ "kind": "deal_lost", "reason": "price", "text": "Caro" });
        assert_eq!(
            answer["timeline"],
            json!([{ "type": "history", "author": "Ana", "change": shown }])
        );
    }

    #[test]
    fn a_deal_shows_the_last_five_leads_and_says_how_many_there_are() {
        for (sent, shown) in [(0, 0), (5, 5), (90, 5)] {
            let leads: Vec<_> = (0..sent).map(|n| json!({ "message": n })).collect();
            let body = json!({ "data": { "id": "d1", "leads": leads } });
            let answer = tool("read_deal").answer(&Value::Null, &body);
            assert_eq!(answer["deal"]["leads"], json!(leads[..shown]));
            assert_eq!(answer["deal"]["leads_total"], json!(sent));
        }
    }

    #[test]
    fn the_records_of_a_call_are_the_ones_asked_and_the_ones_answered() {
        let id = |last: u8| uuid::Uuid::from_bytes([last; 16]);
        let party = json!({ "contact_id": id(2) });
        let body = json!({ "data": { "id": id(1), "stage_id": id(9), "parties": [party],
            "leads": [{ "contact_id": id(3), "message": id(9).to_string() }] } });
        let read = tool("read_deal");
        let input = json!({ "id": id(1) });
        let ids = read.record_ids(&input, &read.answer(&input, &body));
        assert_eq!(ids.deals, [id(1)].into());
        assert_eq!(ids.contacts, [id(2), id(3)].into());
        assert!(ids.books.is_empty() && !read.is_finance());

        let failed = tool("read_contact").record_ids(&json!({ "id": id(4) }), &Value::Null);
        assert_eq!(failed.contacts, [id(4)].into());
        let invented = tool("read_contact").record_ids(&json!({ "id": "texto" }), &Value::Null);
        assert_eq!(invented, crate::RecordIds::default());

        let stages = tool("list_stages");
        let answer = stages.answer(&json!({}), &json!({ "data": [{ "id": id(9) }] }));
        assert_eq!(
            stages.record_ids(&json!({}), &answer),
            crate::RecordIds::default()
        );

        let entry = json!({ "deal": { "id": id(6) } });
        let timeline = tool("read_contact_timeline");
        let input = json!({ "id": id(5) });
        let answer = timeline.answer(&input, &json!({ "data": [entry] }));
        let ids = timeline.record_ids(&input, &answer);
        assert_eq!((ids.contacts, ids.deals), ([id(5)].into(), [id(6)].into()));
    }

    #[test]
    fn numbers_in_free_text_are_hidden_and_contact_data_stays() {
        let body = json!({ "data": { "id": "c1", "notes": "CPF dele: 529.982.247-25",
            "whatsapp": "52998224725", "document": { "type": "cpf", "ending": "25", "number": "52998224725" } } });
        let answer = tool("read_contact").answer(&Value::Null, &body);
        assert_eq!(answer["contact"]["notes"], "CPF dele: [CPF oculto]");
        assert_eq!(answer["contact"]["whatsapp"], "52998224725");
        assert_eq!(
            answer["contact"]["masked_document"],
            json!({ "type": "cpf", "ending": "25" })
        );
    }

    #[test]
    fn a_search_refuses_a_document_and_a_field_that_does_not_exist() {
        let search = tool("search_contacts");
        for input in [
            json!({ "text": "529.982.247-25" }),
            json!({ "text": "11222333000181" }),
            json!({ "text": "a".repeat(201) }),
            json!({ "text": "Ana\u{0}" }),
            json!({ "workspace_id": "x" }),
            json!({ "per_page": 100 }),
            json!({ "page": 0 }),
            json!({ "profile": "owner" }),
            json!([]),
        ] {
            let refused = search.request(&input);
            assert!(
                matches!(refused, Err(UseCaseError::Validation { .. })),
                "{input}"
            );
        }
        let request = search
            .request(&json!({ "text": "Ana & Bia", "page": 2 }))
            .unwrap();
        assert_eq!(
            request.uri(),
            "/api/contacts?per_page=20&text=Ana%20%26%20Bia&page=2"
        );
        let read = tool("read_contact");
        for input in [
            json!({}),
            json!({ "id": "../deals" }),
            json!({ "id": null }),
        ] {
            assert!(read.request(&input).is_err(), "{input}");
        }
    }
}
