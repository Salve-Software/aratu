//! A receipt that leaves the app as a picture, for another app or the photos of the user. One function
//! describes it for the screen and for the picture.

use std::io;
use std::path::PathBuf;

use aratu::images::picture;
use aratu::prelude::*;
use aratu::system::{cache_directory, save_to_photos, share_file};

#[derive(Clone, PartialEq)]
struct Order {
    number: u32,
    lines: Vec<(&'static str, f64)>,
}

pub(crate) fn sample() -> Element {
    let order = signal(Order {
        number: 2_041,
        lines: vec![
            ("Coconut water", 9.0),
            ("Grilled cheese", 14.0),
            ("Mango, two", 11.5),
        ],
    });
    let told = signal(None);
    let share = move || {
        spawn(async move {
            match file_of(order.get_untracked()).await {
                Ok(file) => share_file(file),
                Err(_) => told.set(Some("There is no room for the picture".to_owned())),
            }
        });
    };
    let add = move || {
        spawn(async move {
            let is_added = match file_of(order.get_untracked()).await {
                Ok(file) => save_to_photos(file).await,
                Err(_) => false,
            };
            let words = if is_added {
                "It is among your photos"
            } else {
                "The app may not add to your photos"
            };
            told.set(Some(words.to_owned()));
        });
    };
    page("Your order")
        .child(card().padding(0.0).child(one_of(order, receipt)))
        .child(button("Share").on_tap(share))
        .child(button("Add to photos").kind(ButtonKind::Plain).on_tap(add))
        .child(toast(told))
        .into()
}

// It is for others, whatever colors and letters this user has.
async fn file_of(order: Order) -> io::Result<PathBuf> {
    let file = cache_directory().join(format!("Receipt {}.png", order.number));
    let picture = picture(360.0, move || receipt(order).background(theme::surface));
    let picture = picture.appearance(Appearance::Light).text_scale(1.0);
    picture.save_to(&file).await?;
    Ok(file)
}

fn receipt(order: Order) -> Element {
    let total = order.lines.iter().map(|(_, price)| price).sum::<f64>();
    let line = |(name, price)| amount(body(name), body(money(price, "BRL")));
    column()
        .padding(24.0)
        .gap(12.0)
        .child(title("Kiosk at the pier"))
        .child(caption(format!("Order {}", order.number)))
        .child(separator())
        .children(order.lines.into_iter().map(line))
        .child(separator())
        .child(amount(heading("Total"), heading(money(total, "BRL"))))
}

fn amount(name: Element, price: Element) -> Element {
    row().gap(16.0).child(name.flex(1.0)).child(price)
}
