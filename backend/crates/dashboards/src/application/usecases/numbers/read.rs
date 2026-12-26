use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use shared_kernel::{Actor, UseCaseError, clock};
use tokio::time::{Instant, timeout_at};
use uuid::Uuid;

use crate::application::numbers::{Ask, Counted, CreditCard, NumberReader, Reading, ReadingLimit};
use crate::enterprise::entities::{CardData, readable};
use crate::enterprise::value_objects::{Grouping, Measure, Source, Span};

const MAX_ROWS: usize = 1_000;

pub struct CardNumbers {
    pub id: String,
    pub state: CardState,
}

pub enum CardState {
    Ready(ReadyNumbers),
    /// The same for a book of another account, an invented one, a role that does not reach it and a part that is off.
    NoAccess,
    Failed,
}

pub struct ReadyNumbers {
    pub measures: Vec<Measure>,
    pub group_by: Option<Grouping>,
    pub span: Option<Span>,
    pub columns: Vec<ColumnTotal>,
    pub rows: Option<Vec<NamedRow>>,
    pub is_whole: bool,
    pub undated: Option<u64>,
    pub counted: Option<Counted>,
    pub credit_card: Option<CreditCard>,
}

pub struct ColumnTotal {
    pub total: Option<i64>,
    /// Of the month before. Only when the period is one month.
    pub previous: Option<i64>,
}

pub struct NamedRow {
    pub key: String,
    pub name: String,
    pub values: Vec<Option<i64>>,
}

struct Asked {
    place: usize,
    now: Ask,
    before: Option<Ask>,
}

pub struct ReadNumbersUseCase {
    reader: Arc<dyn NumberReader>,
    limit: Arc<dyn ReadingLimit>,
    /// Of the whole reading, the wait for the previous one of the same person included.
    time: Duration,
    turns: Mutex<HashMap<Uuid, Arc<tokio::sync::Mutex<()>>>>,
}

impl ReadNumbersUseCase {
    pub fn new(
        reader: Arc<dyn NumberReader>,
        limit: Arc<dyn ReadingLimit>,
        time: Duration,
    ) -> Self {
        Self {
            reader,
            limit,
            time,
            turns: Mutex::default(),
        }
    }

    /// One for each card, in order. What fails or does not arrive in time is lost only to its card.
    pub async fn handle(
        &self,
        actor: &Actor,
        cards: Vec<CardData>,
    ) -> Result<Vec<CardNumbers>, UseCaseError> {
        // The chat reads no dashboard.
        actor.require_change()?;
        let cards = readable(cards)?;
        self.limit.admit(actor.user_id()).await?;

        let deadline = Instant::now() + self.time;
        let today = clock::business_date(clock::now());
        let mut batches: Vec<Vec<Asked>> = Vec::new();
        for (place, card) in cards.iter().enumerate() {
            let Some(asked) = asked(place, card, today) else {
                continue;
            };
            // A book is read once for all of its cards. The others are read card by card, so that one that fails
            // does not lose the ones already read.
            let same = |batch: &&mut Vec<Asked>| {
                let first = batch
                    .first()
                    .map(|first| (first.now.source, first.now.book_id));
                asked.now.book_id.is_some() && first == Some((asked.now.source, asked.now.book_id))
            };
            match batches.iter_mut().find(same) {
                Some(batch) => batch.push(asked),
                None => batches.push(vec![asked]),
            }
        }

        let mut states: Vec<CardState> = cards.iter().map(|_| CardState::Failed).collect();
        // One at a time: a page that asks again and again waits for itself, not for the others.
        let turn = self.turn_of(actor.user_id());
        let Ok(_turn) = timeout_at(deadline, turn.lock()).await else {
            tracing::warn!(
                "a dashboard waited in vain for the previous reading of the same person"
            );
            return Ok(answers(cards, states));
        };
        for batch in batches {
            if Instant::now() >= deadline {
                tracing::warn!("the time of a dashboard ended before all of its cards");
                break;
            }
            let asks: Vec<Ask> = batch
                .iter()
                .flat_map(|asked| [Some(asked.now.clone()), asked.before.clone()])
                .flatten()
                .collect();
            let read = match timeout_at(deadline, self.reader.read(actor, &asks)).await {
                Ok(read) => read,
                Err(_) => {
                    tracing::warn!(source = ?asks[0].source, "a card took all the time of its dashboard");
                    break;
                }
            };
            let mut read = match read {
                Ok(read) => read.into_iter(),
                Err(UseCaseError::Forbidden | UseCaseError::NotFound(_)) => {
                    for asked in batch {
                        states[asked.place] = CardState::NoAccess;
                    }
                    continue;
                }
                Err(error) => {
                    tracing::error!(%error, "cards of a dashboard were not read");
                    continue;
                }
            };
            for asked in batch {
                let now = read.next();
                let before = asked.before.as_ref().and_then(|_| read.next()).flatten();
                states[asked.place] = match now {
                    Some(Some(now)) => CardState::Ready(ready(asked.now, now, before)),
                    Some(None) => CardState::NoAccess,
                    None => CardState::Failed,
                };
            }
        }
        Ok(answers(cards, states))
    }

    fn turn_of(&self, user_id: Uuid) -> Arc<tokio::sync::Mutex<()>> {
        let mut turns = self.turns.lock().unwrap_or_else(PoisonError::into_inner);
        turns.retain(|_, turn| Arc::strong_count(turn) > 1);
        turns.entry(user_id).or_default().clone()
    }
}

fn answers(cards: Vec<CardData>, states: Vec<CardState>) -> Vec<CardNumbers> {
    cards
        .into_iter()
        .zip(states)
        .map(|(card, state)| CardNumbers { id: card.id, state })
        .collect()
}

/// None only for a card without a source, which `readable` refuses.
fn asked(place: usize, card: &CardData, today: time::Date) -> Option<Asked> {
    let source = card.source?;
    let ask = |span| Ask {
        source,
        measures: card.measures.clone(),
        group_by: card.group_by,
        span,
        book_id: card.book_id,
        category_id: card.category_id,
        stage_id: card.stage_id,
        card_id: card.card_id,
        with_pending: card.with_pending,
        today,
    };
    let before = card.period.and_then(|period| period.month_before(today));
    Some(Asked {
        place,
        // Only what is to be received is of the month. The rest is of every month, and the answer says no dates.
        now: ask(card
            .period
            .filter(|_| source != Source::RentalMonth || card.measures == [Measure::ToReceive])
            .map(|period| period.span(today))),
        before: before
            // The rent of a month is what is open now: there is no picture of the month before.
            .filter(|_| source != Source::RentalMonth)
            .map(|span| Ask {
                group_by: None,
                ..ask(Some(span))
            }),
    })
}

fn ready(ask: Ask, read: Reading, before: Option<Reading>) -> ReadyNumbers {
    let previous = before.map(|before| before.totals).unwrap_or_default();
    let totals = read.totals.into_iter().enumerate();
    let is_by_month = ask.group_by == Some(Grouping::Month);
    let mut rows = read.rows;
    let is_whole = rows.as_ref().is_none_or(|rows| rows.len() <= MAX_ROWS);
    if let Some(rows) = &mut rows {
        rows.truncate(MAX_ROWS);
    }
    let rows = rows.map(|rows| {
        rows.into_iter()
            .map(|row| NamedRow {
                name: match is_by_month {
                    true => month_name(&row.key),
                    false => row.name.unwrap_or_default(),
                },
                key: row.key,
                values: row.values,
            })
            .collect()
    });
    ReadyNumbers {
        measures: ask.measures,
        group_by: ask.group_by,
        span: ask.span,
        columns: totals
            .map(|(place, total)| ColumnTotal {
                total,
                previous: previous.get(place).copied().flatten(),
            })
            .collect(),
        rows,
        is_whole,
        undated: read.undated,
        counted: read.counted,
        credit_card: read.credit_card,
    }
}

/// "Dezembro de 2026", of a key as 2026-12: written whole, or a spreadsheet turns it into a date.
fn month_name(key: &str) -> String {
    const NAMES: [&str; 12] = [
        "Janeiro",
        "Fevereiro",
        "Março",
        "Abril",
        "Maio",
        "Junho",
        "Julho",
        "Agosto",
        "Setembro",
        "Outubro",
        "Novembro",
        "Dezembro",
    ];
    let name = key.split_once('-').and_then(|(year, month)| {
        let place = month.parse::<usize>().ok()?.checked_sub(1)?;
        Some(format!("{} de {year}", NAMES.get(place)?))
    });
    name.unwrap_or_else(|| key.to_string())
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use shared_kernel::Channel;

    use super::*;
    use crate::application::numbers::ReadingRow;
    use crate::enterprise::entities::card::tests::{finance, formula, numbers};
    use crate::enterprise::value_objects::{Chart, Period};

    const TIME: Duration = Duration::from_millis(300);

    /// Each book answers in its own way, and open deals never do.
    #[derive(Default)]
    struct Books {
        slow: Option<Uuid>,
        removed: Option<Uuid>,
        broken: Option<Uuid>,
        many_rows: bool,
        asks: Mutex<Vec<usize>>,
    }

    #[async_trait]
    impl NumberReader for Books {
        async fn read(
            &self,
            _actor: &Actor,
            asks: &[Ask],
        ) -> Result<Vec<Option<Reading>>, UseCaseError> {
            self.asks.lock().unwrap().push(asks.len());
            let book_id = asks[0].book_id;
            assert!(asks.iter().all(|ask| ask.book_id == book_id));
            if asks[0].source == Source::OpenDeals {
                return Err(UseCaseError::Forbidden);
            }
            if asks[0].source == Source::LostDeals {
                let one = Reading {
                    totals: vec![Some(1)],
                    ..Reading::default()
                };
                return match asks.iter().any(|ask| ask.group_by.is_some()) {
                    true => Err(UseCaseError::Internal("statement timeout".into())),
                    false => Ok(vec![Some(one); asks.len()]),
                };
            }
            if book_id == self.removed {
                return Err(UseCaseError::NotFound("book"));
            }
            if book_id == self.broken {
                return Err(UseCaseError::Internal("statement timeout".into()));
            }
            if book_id == self.slow {
                std::future::pending::<()>().await;
            }
            let answer = |(place, ask): (usize, &Ask)| {
                let row = |index: usize| ReadingRow {
                    key: format!("2026-{:02}", index % 12 + 1),
                    name: None,
                    values: vec![Some(1)],
                };
                let rows = if self.many_rows { 1_001 } else { 12 };
                ask.category_id.is_none().then(|| Reading {
                    totals: vec![i64::try_from(place).ok(); ask.measures.len()],
                    rows: ask.group_by.map(|_| (0..rows).map(row).collect()),
                    ..Reading::default()
                })
            };
            Ok(asks.iter().enumerate().map(answer).collect())
        }
    }

    struct NoLimit;

    #[async_trait]
    impl ReadingLimit for NoLimit {
        async fn admit(&self, _user_id: Uuid) -> Result<(), UseCaseError> {
            Ok(())
        }
    }

    fn person() -> Actor {
        let [user_id, workspace_id] = [Uuid::now_v7(), Uuid::now_v7()];
        Actor::new(user_id, workspace_id, Vec::new(), Channel::Web)
    }

    fn use_case(books: Books) -> (Arc<Books>, ReadNumbersUseCase) {
        let books = Arc::new(books);
        let use_case = ReadNumbersUseCase::new(books.clone(), Arc::new(NoLimit), TIME);
        (books, use_case)
    }

    fn of_book(id: &str, book_id: Uuid) -> CardData {
        CardData {
            book_id: Some(book_id),
            ..finance(id)
        }
    }

    fn states(cards: &[CardNumbers]) -> Vec<&'static str> {
        let state = |card: &CardNumbers| match card.state {
            CardState::Ready(_) => "ok",
            CardState::NoAccess => "no_access",
            CardState::Failed => "failed",
        };
        cards.iter().map(state).collect()
    }

    #[tokio::test]
    async fn each_card_has_its_own_answer_and_the_time_is_of_all() {
        let [open, removed, broken, slow] = [(); 4].map(|()| Uuid::now_v7());
        let (books, use_case) = use_case(Books {
            slow: Some(slow),
            removed: Some(removed),
            broken: Some(broken),
            ..Books::default()
        });
        let cards = vec![
            of_book("a", open),
            numbers("b"),
            of_book("c", removed),
            of_book("d", broken),
            CardData {
                category_id: Some(Uuid::now_v7()),
                ..of_book("e", open)
            },
            of_book("f", slow),
            CardData {
                source: Some(Source::Customers),
                ..numbers("g")
            },
        ];
        let started = Instant::now();
        let read = use_case.handle(&person(), cards).await.unwrap();
        assert!(started.elapsed() < TIME * 10);
        let expected = [
            "ok",
            "no_access",
            "no_access",
            "failed",
            "no_access",
            "failed",
            "failed",
        ];
        assert_eq!(states(&read), expected);
        let ids: Vec<&str> = read.iter().map(|card| card.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c", "d", "e", "f", "g"]);
        // The two cards of a book are one reading, each with its month before. Nothing starts after the time ends.
        assert_eq!(*books.asks.lock().unwrap(), [4, 1, 2, 2, 2]);
    }

    #[tokio::test]
    async fn a_card_that_fails_loses_no_other_of_the_same_screen() {
        let (books, use_case) = use_case(Books::default());
        let lost = |id: &str| CardData {
            source: Some(Source::LostDeals),
            ..numbers(id)
        };
        let failing = CardData {
            group_by: Some(Grouping::Reason),
            chart: Some(Chart::Bar),
            ..lost("b")
        };
        let cards = vec![lost("a"), failing, lost("c")];
        let read = use_case.handle(&person(), cards).await.unwrap();
        assert_eq!(states(&read), ["ok", "failed", "ok"]);
        assert_eq!(*books.asks.lock().unwrap(), [1, 1, 1]);
    }

    #[tokio::test]
    async fn a_month_has_its_name_and_only_one_month_has_a_month_before() {
        let (_, use_case) = use_case(Books::default());
        let year = CardData {
            period: Some(Period::ThisYear),
            group_by: Some(Grouping::Month),
            chart: Some(Chart::Bar),
            ..finance("b")
        };
        let cards = vec![finance("a"), year.clone()];
        let read = use_case.handle(&person(), cards).await.unwrap();
        let ready = |place: usize| match &read[place].state {
            CardState::Ready(ready) => ready,
            _ => panic!("not ready"),
        };
        assert_eq!(ready(0).columns[0].total, Some(0));
        assert_eq!(ready(0).columns[0].previous, Some(1));
        assert!(ready(0).rows.is_none());
        assert_eq!(ready(1).columns[0].previous, None);
        let rows = ready(1).rows.as_ref().unwrap();
        assert_eq!((rows[2].name.as_str(), rows.len()), ("Março de 2026", 12));
        assert!(ready(1).is_whole);

        let (_, many) = self::use_case(Books {
            many_rows: true,
            ..Books::default()
        });
        let read = many.handle(&person(), vec![year]).await.unwrap();
        let CardState::Ready(cut) = &read[0].state else {
            panic!("not ready");
        };
        assert_eq!(cut.rows.as_ref().unwrap().len(), 1_000);
        assert!(!cut.is_whole);
    }

    #[tokio::test]
    async fn a_person_reads_one_at_a_time_and_holds_nobody_else() {
        let (books, use_case) = use_case(Books::default());
        let (ana, bia) = (person(), person());
        let read = async |who: &Actor| {
            let read = use_case.handle(who, vec![finance("a")]).await;
            states(&read.unwrap())
        };
        let turn = use_case.turn_of(ana.user_id());
        let reading = turn.lock().await;
        assert_eq!(read(&ana).await, ["failed"], "it waited in vain");
        assert_eq!(read(&bia).await, ["ok"]);
        drop(reading);
        drop(turn);
        assert_eq!(read(&ana).await, ["ok"]);
        assert_eq!(books.asks.lock().unwrap().len(), 2);
        assert_eq!(use_case.turns.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn only_whole_cards_of_numbers_are_read_and_never_by_the_chat() {
        let (books, use_case) = use_case(Books::default());
        let card = |place: usize| numbers(&format!("c{place}"));
        let books_of = |count: usize| -> Vec<CardData> {
            let cards = (0..count).map(|place| of_book(&format!("c{place}"), Uuid::now_v7()));
            cards.collect()
        };
        for (field, cards) in [
            ("cards[0].kind", vec![formula("a", "=1")]),
            ("cards[1].id", vec![numbers("a"), numbers("a")]),
            ("cards", (0..25).map(card).collect()),
            ("cards[5].filter.book_id", books_of(6)),
        ] {
            let refused = use_case.handle(&person(), cards).await.err().unwrap();
            assert_eq!(refused.body().error.field.as_deref(), Some(field));
        }
        let chat = Actor::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Vec::new(),
            Channel::Assistant,
        );
        let refused = use_case.handle(&chat, vec![numbers("a")]).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
        assert!(books.asks.lock().unwrap().is_empty());
        assert_eq!(
            use_case.handle(&person(), books_of(5)).await.unwrap().len(),
            5
        );
    }
}
