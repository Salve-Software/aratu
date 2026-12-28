//! What of a chart is seen.

use aratu_ui::Memo;

use crate::plan::{Plan, Shared};
use crate::scales::Scales;

#[derive(Clone, Copy)]
pub(crate) struct Stage {
    pub(crate) plan: Memo<Shared>,
}

impl Stage {
    pub(crate) fn with<R>(self, f: impl FnOnce(&Plan, &Scales) -> R) -> R {
        self.plan.with(|Shared(plan)| f(plan, &plan.layout.scales))
    }
}
