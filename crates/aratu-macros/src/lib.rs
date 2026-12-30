//! The macros that check the words of an app in each of its languages, and its widgets.

mod input;
mod manifest;
mod output;
mod plurals;
#[cfg(test)]
mod tests;
mod text;

use proc_macro::TokenStream;
use quote::quote;

use input::Input;
use manifest::Manifest;

/// Writes a function for each word, for the macro `words` of `aratu-ui`, which says how it is used.
#[proc_macro]
pub fn write_words(tokens: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(tokens as Input);
    let manifest = Manifest::of_this_crate();
    output::words(&input, &manifest).into()
}

/// Does not compile unless these are the widgets that the `Cargo.toml` of the crate has, for the macro `widgets` of
/// `aratu`.
#[proc_macro]
pub fn check_widgets(functions: TokenStream) -> TokenStream {
    let manifest = Manifest::of_this_crate();
    let problems = manifest.problems_of_widgets(functions.into());
    let problems = problems.iter().map(syn::Error::to_compile_error);
    let follows = manifest.followed();
    quote!(#(#problems)* #follows).into()
}

/// Returns the languages that the `Cargo.toml` of the crate has, as `&'static [&'static str]`.
#[proc_macro]
pub fn read_languages(_: TokenStream) -> TokenStream {
    let manifest = Manifest::of_this_crate();
    let (languages, problem) = match manifest.languages() {
        Ok(languages) => (languages, None),
        Err(problem) => (Vec::new(), Some(problem.to_compile_error())),
    };
    let follows = manifest.followed();
    quote!({ #problem #follows &[#(#languages),*] as &'static [&'static str] }).into()
}
