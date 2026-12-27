//! What is written in `words!`: each word with its values, and what it is in each language.

use proc_macro2::{Span, TokenStream, TokenTree};
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::token::{Brace, Paren};
use syn::{Attribute, Error, Ident, LitInt, LitStr, Token, Visibility, braced, parenthesized};

const SHAPE: &str = "a word is written as `bought(done, all) { en: \"{done} of {all}\", … }`";

pub(crate) struct Input {
    pub(crate) root: TokenStream,
    pub(crate) languages_of_test: Vec<String>,
    pub(crate) words: Vec<Word>,
}

pub(crate) struct Word {
    pub(crate) attributes: Vec<Attribute>,
    pub(crate) visibility: Visibility,
    pub(crate) name: Ident,
    pub(crate) values: Vec<Value>,
    pub(crate) translations: Vec<Translation>,
    pub(crate) problem: Option<Error>,
}

pub(crate) struct Value {
    pub(crate) name: Ident,
    pub(crate) kind: Option<TokenStream>,
    pub(crate) is_span: bool,
}

pub(crate) struct Translation {
    pub(crate) language: String,
    pub(crate) span: Span,
    pub(crate) said: Said,
}

pub(crate) enum Said {
    Always(LitStr),
    ByCount(Span, Vec<(Ident, LitStr)>),
}

impl Parse for Input {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let (root, languages);
        parenthesized!(root in input);
        parenthesized!(languages in input);
        let languages = Punctuated::<LitStr, Token![,]>::parse_terminated(&languages)?;
        let mut words = Vec::new();
        while !input.is_empty() {
            words.push(input.parse()?);
            let _ = input.parse::<Option<Token![,]>>()?;
        }
        Ok(Self {
            root: root.parse()?,
            languages_of_test: languages.iter().map(LitStr::value).collect(),
            words,
        })
    }
}

impl Parse for Word {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let attributes = Attribute::parse_outer(input)?;
        let visibility = input.parse()?;
        let name: Ident = input
            .parse()
            .map_err(|error| Error::new(error.span(), SHAPE))?;
        let mut values = Punctuated::<Value, Token![,]>::new();
        if input.peek(Paren) {
            let inside;
            parenthesized!(inside in input);
            values = Punctuated::parse_terminated(&inside)?;
        }
        if !input.peek(Brace) {
            return Err(input.error(SHAPE));
        }
        let inside;
        braced!(inside in input);
        let inside: TokenStream = inside.parse()?;
        let (translations, problem) = match syn::parse2::<Translations>(inside) {
            Ok(translations) => (translations.0, None),
            Err(problem) => (Vec::new(), Some(problem)),
        };
        Ok(Self {
            attributes,
            visibility,
            name,
            values: values.into_iter().collect(),
            translations,
            problem,
        })
    }
}

impl Parse for Value {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let name = input.parse()?;
        let mut kind = None;
        if input.parse::<Option<Token![:]>>()?.is_some() {
            let mut tokens = TokenStream::new();
            while !(input.is_empty() || input.peek(Token![,])) {
                tokens.extend([input.parse::<TokenTree>()?]);
            }
            kind = Some(tokens);
        }
        let last = kind.clone().into_iter().flatten().last();
        let is_span = last.is_some_and(|last| last.to_string() == "Span");
        Ok(Self {
            name,
            kind,
            is_span,
        })
    }
}

struct Translations(Vec<Translation>);

impl Parse for Translations {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let all = Punctuated::<Translation, Token![,]>::parse_terminated(input)?;
        Ok(Self(all.into_iter().collect()))
    }
}

impl Parse for Translation {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let (language, span) = parse_language(input)?;
        input.parse::<Token![:]>()?;
        let said = if input.peek(Brace) {
            let inside;
            let braces = braced!(inside in input);
            let forms = Punctuated::<Form, Token![,]>::parse_terminated(&inside)?;
            let forms = forms.into_iter().map(|Form(name, text)| (name, text));
            Said::ByCount(braces.span.join(), forms.collect())
        } else {
            Said::Always(input.parse()?)
        };
        Ok(Self {
            language,
            span,
            said,
        })
    }
}

struct Form(Ident, LitStr);

impl Parse for Form {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let name = input.call(Ident::parse_any)?;
        input.parse::<Token![:]>()?;
        Ok(Self(name, input.parse()?))
    }
}

fn parse_language(input: ParseStream) -> syn::Result<(String, Span)> {
    if input.peek(LitStr) {
        let text: LitStr = input.parse()?;
        return Ok((text.value(), text.span()));
    }
    let first = input.call(Ident::parse_any)?;
    let mut language = first.to_string().replace('_', "-");
    while input.parse::<Option<Token![-]>>()?.is_some() {
        language.push('-');
        if input.peek(LitInt) {
            language.push_str(input.parse::<LitInt>()?.base10_digits());
        } else {
            language.push_str(&input.call(Ident::parse_any)?.to_string());
        }
    }
    Ok((language, first.span()))
}
