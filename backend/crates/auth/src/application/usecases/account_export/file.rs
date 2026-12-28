use shared_kernel::{UseCaseError, clock, csv_heading, csv_line};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::ports::AccountSheets;
use crate::application::usecases::own_data::archive;

const READ_ME: &str = "LEIA-ME.txt";

pub struct BuiltFile {
    pub bytes: Vec<u8>,
    pub left_out: i64,
}

/// `None` past `most_bytes`. It never holds more than the texts of the file and the file itself.
pub async fn build(
    sheets: &dyn AccountSheets,
    workspace_id: Uuid,
    most_bytes: usize,
    now: OffsetDateTime,
) -> Result<Option<BuiltFile>, UseCaseError> {
    let left_out = sheets.left_out(workspace_id).await?;
    let mut files = vec![(READ_ME.to_string(), read_me(left_out, now).into_bytes())];
    let mut size = 0;
    for sheet in sheets.sheets() {
        let mut csv = csv_heading(sheet.columns);
        let mut after = None;
        loop {
            let page = sheets.page(workspace_id, sheet.file, after).await?;
            for row in &page.rows {
                csv.push_str(&csv_line(row));
            }
            if size + csv.len() > most_bytes {
                return Ok(None);
            }
            after = page.next;
            if after.is_none() {
                break;
            }
        }
        size += csv.len();
        files.push((sheet.file.to_string(), csv.into_bytes()));
    }
    let bytes = archive(files).map_err(|error| UseCaseError::Internal(error.to_string()))?;
    Ok(Some(BuiltFile { bytes, left_out }))
}

fn read_me(left_out: i64, now: OffsetDateTime) -> String {
    let left_out = match left_out {
        0 => "Nenhum cliente ficou de fora por pedido para apagar os dados.".to_string(),
        1 => "1 cliente ficou de fora, porque pediram para apagar os dados dele.".to_string(),
        many => {
            format!("{many} clientes ficaram de fora, porque pediram para apagar os dados deles.")
        }
    };
    [
        "Imobflix: clientes e negócios da sua conta",
        &format!("Feito em {}.", clock::written_business_time(now)),
        "",
        "clientes.csv: os clientes da conta.",
        "negocios.csv: os negócios de venda e de aluguel, com o funil, a etapa, os valores e os nomes das pessoas. No aluguel, o valor é o de um mês.",
        "",
        "CPF, CNPJ e RG aparecem só com os 2 últimos caracteres.",
        "Não estão aqui: imóveis, locações e empreendimentos, finanças, contratos, arquivos e fotos.",
        "Também não estão, de cada cliente: histórico, follow-ups, visitas, o que procura e quem indicou.",
        "De cada negócio: histórico, propostas, checklist, etiquetas e o link do contrato.",
        "Nem os modelos de contrato, os formulários e o site, os painéis e as conversas com a IA.",
        "Os seus próprios dados, como cadastro, acessos e aparelhos com avisos, vão em \"Baixar meus dados\".",
        &left_out,
        "Em um negócio, \"Cliente fora do arquivo\" é alguém que foi apagado ou que ficou de fora.",
        "",
        "Este arquivo tem dados pessoais dos seus clientes. Guarde em um lugar seguro e apague quando não precisar mais.",
        "",
    ]
    .join("\r\n")
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read};

    use async_trait::async_trait;
    use shared_kernel::SheetPage;
    use time::macros::datetime;
    use zip::ZipArchive;

    use super::*;
    use crate::application::ports::Sheet;

    /// Three pages of one row, and then an empty sheet.
    struct Pages;

    #[async_trait]
    impl AccountSheets for Pages {
        fn sheets(&self) -> Vec<Sheet> {
            let sheet = |file| Sheet {
                file,
                columns: &["Nome"],
            };
            vec![sheet("clientes.csv"), sheet("negocios.csv")]
        }

        async fn page(
            &self,
            _: Uuid,
            file: &str,
            after: Option<Uuid>,
        ) -> Result<SheetPage, UseCaseError> {
            if file == "negocios.csv" {
                return Ok(SheetPage::default());
            }
            let page = after.map_or(1, |id| id.as_u128());
            Ok(SheetPage {
                rows: vec![vec![format!("=Pessoa {page}").into()]],
                next: (page < 3).then(|| Uuid::from_u128(page + 1)),
            })
        }

        async fn left_out(&self, _: Uuid) -> Result<i64, UseCaseError> {
            Ok(2)
        }

        async fn somebody_left_since(
            &self,
            _: Uuid,
            _: OffsetDateTime,
        ) -> Result<bool, UseCaseError> {
            Ok(false)
        }
    }

    async fn built(most_bytes: usize) -> Option<BuiltFile> {
        let now = datetime!(2026-01-01 02:05 UTC);
        build(&Pages, Uuid::now_v7(), most_bytes, now)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn every_page_is_there_and_the_text_says_how_many_were_left_out() {
        let file = built(1024).await.unwrap();
        assert_eq!(file.left_out, 2);
        let mut archive = ZipArchive::new(Cursor::new(file.bytes)).unwrap();
        let mut read = |index| {
            let mut text = String::new();
            let mut file = archive.by_index(index).unwrap();
            file.read_to_string(&mut text).unwrap();
            text
        };
        let read_me = read(0);
        assert!(read_me.contains("Feito em 31/12/2025 às 23:05."));
        assert!(read_me.contains("2 clientes ficaram de fora"));
        for left_out in [
            "finanças",
            "visitas",
            "o que procura",
            "propostas",
            "painéis",
            "aparelhos com avisos",
        ] {
            assert!(read_me.contains(left_out), "{left_out}");
        }
        assert_eq!(
            read(1),
            "\u{feff}\"Nome\"\r\n\"'=Pessoa 1\"\r\n\"'=Pessoa 2\"\r\n\"'=Pessoa 3\"\r\n"
        );
        assert_eq!(read(2), "\u{feff}\"Nome\"\r\n");
        assert_eq!(archive.len(), 3);
    }

    #[tokio::test]
    async fn past_the_limit_it_stops_reading() {
        assert!(built(40).await.is_none());
    }
}
