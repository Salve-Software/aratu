//! The app for maps that the phone has, for a way: this one does not know the streets.

use aratu_geo::Place;
use aratu_system::open_url;

const IS_APPLE: bool = cfg!(target_vendor = "apple");

fn escaped(words: &str) -> String {
    let bytes = words.bytes().map(|byte| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
            char::from(byte).to_string()
        }
        _ => format!("%{byte:02X}"),
    });
    bytes.collect()
}

fn address_of(place: Place, name: &str, is_apple: bool) -> String {
    let Place {
        latitude,
        longitude,
    } = place;
    let name = escaped(name);
    if is_apple {
        format!("https://maps.apple.com/?ll={latitude},{longitude}&q={name}")
    } else {
        format!("geo:{latitude},{longitude}?q={latitude},{longitude}({name})")
    }
}

fn address_of_way(place: Place, is_apple: bool) -> String {
    let Place {
        latitude,
        longitude,
    } = place;
    if is_apple {
        format!("https://maps.apple.com/?daddr={latitude},{longitude}")
    } else {
        format!("https://www.google.com/maps/dir/?api=1&destination={latitude},{longitude}")
    }
}

/// Shows a place in the app for maps of the phone, with a name.
pub fn open_in_maps(place: Place, name: &str) {
    open_url(&address_of(place, name, IS_APPLE));
}

/// Shows the way to a place, from where the user is, in the app for maps of the phone.
pub fn open_way_to(place: Place) {
    open_url(&address_of_way(place, IS_APPLE));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_phone_gets_the_address_that_it_knows() {
        let harbor = Place::new(-27.5954, -48.548);
        let addresses = [true, false].map(|is_apple| address_of(harbor, "Café & bar", is_apple));
        assert_eq!(
            addresses[0],
            "https://maps.apple.com/?ll=-27.5954,-48.548&q=Caf%C3%A9%20%26%20bar"
        );
        assert_eq!(
            addresses[1],
            "geo:-27.5954,-48.548?q=-27.5954,-48.548(Caf%C3%A9%20%26%20bar)"
        );
        assert!(address_of_way(harbor, true).ends_with("?daddr=-27.5954,-48.548"));
        assert!(address_of_way(harbor, false).ends_with("&destination=-27.5954,-48.548"));
    }
}
