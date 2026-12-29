//! Going by what the system tells: until it is good enough, or on and on.

use std::time::Duration;

use aratu_ui::{fact_of_now, now};

use crate::news::News;
use crate::platform::Updates;
use crate::{Accuracy, Error, Here, Position};

const LONGEST: Duration = Duration::from_secs(30);

pub(crate) async fn find(accuracy: Accuracy) -> Result<Position, Error> {
    let (news, teller) = News::new();
    let updates = teller.map(|teller| Updates::start(accuracy, teller));
    let can_be_exact = || updates.as_ref().is_some_and(|updates| updates.can_be_exact);
    let accuracy = if fact_of_now("a position is exact", can_be_exact) {
        accuracy
    } else {
        Accuracy::Rough
    };
    best_of(accuracy, &news).await
}

async fn best_of(accuracy: Accuracy, news: &News) -> Result<Position, Error> {
    let began = now();
    let mut best: Option<Position> = None;
    loop {
        let patience = best.map_or(LONGEST, |best| accuracy.patience_with(&best));
        let waited = now().saturating_duration_since(began);
        let patience = patience.min(LONGEST).saturating_sub(waited);
        if patience.is_zero() {
            return best.ok_or(Error::NotFound);
        }
        match news.next_within(patience).await {
            Some(Ok(position)) if accuracy.is_recent(&position) => {
                let is_better = best.is_none_or(|best| position.accuracy <= best.accuracy);
                best = if is_better { Some(position) } else { best };
            }
            Some(Err(error)) => return Err(error),
            Some(Ok(_)) | None => {}
        }
    }
}

pub(crate) async fn follow(accuracy: Accuracy, here: Here) {
    let (news, teller) = News::new();
    let _updates = teller.map(|teller| Updates::start(accuracy, teller));
    loop {
        match news.next().await {
            Ok(position) if !accuracy.is_recent(&position) => {}
            told => here.set(told),
        }
    }
}
