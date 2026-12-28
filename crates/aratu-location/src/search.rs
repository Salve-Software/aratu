//! Going by what the system tells: until it is good enough, or on and on.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::news::News;
use crate::platform::Updates;
use crate::{Accuracy, Error, Here, Position};

const LONGEST: Duration = Duration::from_secs(30);

pub(crate) async fn find(accuracy: Accuracy) -> Result<Position, Error> {
    let news = Arc::new(News::default());
    let updates = Updates::start(accuracy, &news);
    let accuracy = if updates.can_be_exact {
        accuracy
    } else {
        Accuracy::Rough
    };
    best_of(accuracy, &news).await
}

async fn best_of(accuracy: Accuracy, news: &News) -> Result<Position, Error> {
    let began = Instant::now();
    let mut best: Option<Position> = None;
    loop {
        let patience = best.map_or(LONGEST, |best| accuracy.patience_with(&best));
        let patience = patience.min(LONGEST).saturating_sub(began.elapsed());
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
    let news = Arc::new(News::default());
    let _updates = Updates::start(accuracy, &news);
    loop {
        match news.next().await {
            Ok(position) if !accuracy.is_recent(&position) => {}
            told => here.set(told),
        }
    }
}
