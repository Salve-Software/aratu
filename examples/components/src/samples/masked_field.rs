use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let (phone, plate) = (signal(String::new()), signal(String::new()));
    column()
        .gap(16.0)
        .child(
            masked_field(phone, "(##) ####-####|(##) #####-####")
                .label("Phone")
                .placeholder("(11) 98765-4321")
                .autofill(Autofill::Phone),
        )
        .child(masked_field(plate, "AAA-#*##").label("Plate"))
        .child(caption(move || {
            format!("Without signs: {} {}", phone.get(), plate.get())
        }))
}
