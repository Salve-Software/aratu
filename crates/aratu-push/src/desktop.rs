//! Computers, to which no server sends.

use aratu_ui::Sender;

use crate::Message;
use crate::phone::Told;

pub(crate) fn prepare() {}

pub(crate) fn tell(_teller: Sender<Told>) {}

pub(crate) fn register() {}

pub(crate) fn answer(_number: u64, message: Message, is_shown: bool) {
    if is_shown {
        message.show();
    }
}
