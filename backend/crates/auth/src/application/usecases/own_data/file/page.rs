use shared_kernel::clock;
use time::OffsetDateTime;

use super::{Content, Field, Section};

const HEAD: &str = r#"<!doctype html>
<html lang="pt-BR">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<title>Meus dados no Imobflix</title>
<style>
body { font-family: system-ui, sans-serif; line-height: 1.5; max-width: 48rem; margin: 0 auto; padding: 1.5rem; color: #1f2933; background: #fff; }
h2 { margin-top: 2.5rem; border-bottom: 1px solid #cbd2d9; padding-bottom: .25rem; }
dl { margin: 0 0 1rem; padding: .75rem 1rem; border: 1px solid #cbd2d9; border-radius: .5rem; }
dl div { display: flex; flex-wrap: wrap; gap: 0 1rem; padding: .25rem 0; }
dt { flex: 0 0 14rem; color: #52606d; }
dd { flex: 1 1 14rem; margin: 0; overflow-wrap: anywhere; white-space: pre-line; }
</style>
</head>
<body>
<main>
<h1>Meus dados no Imobflix</h1>
"#;

pub fn render(sections: &[Section], now: OffsetDateTime) -> String {
    let mut page = String::from(HEAD);
    page.push_str(&format!(
        "<p>Cópia feita em {}, no horário de Brasília. Os mesmos dados estão no arquivo dados.json.</p>\n\
         <p>Este arquivo tem CPF, dados bancários e Pix. Guarde em um lugar seguro.</p>\n",
        clock::written_business_time(now)
    ));
    for section in sections {
        page.push_str(&format!("<h2>{}</h2>\n", escaped(section.title)));
        match &section.content {
            Content::One(fields) => push_record(&mut page, fields),
            Content::Many(records) if records.is_empty() => {
                page.push_str("<p>Nada registrado.</p>\n");
            }
            Content::Many(records) => {
                for fields in records {
                    push_record(&mut page, fields);
                }
            }
        }
    }
    page.push_str("</main>\n</body>\n</html>\n");
    page
}

fn push_record(page: &mut String, fields: &[Field]) {
    page.push_str("<dl>\n");
    for field in fields {
        let shown = field.shown.as_deref().unwrap_or("Não informado");
        page.push_str(&format!(
            "<div><dt>{}</dt><dd>{}</dd></div>\n",
            escaped(field.label),
            escaped(shown)
        ));
    }
    page.push_str("</dl>\n");
}

fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            character => escaped.push(character),
        }
    }
    escaped
}
